// Copyright (c) 2024 DDN. All rights reserved.
// Use of this source code is governed by a MIT-style
// license that can be found in the LICENSE file.

use crate::{
    ChangeLogUser, ChangelogStat,
    base_parsers::{digits, param, period, target, till_newline, till_period},
    types::{Param, Record, Target, TargetStat, TargetStats, TargetVariant},
};
use combine::{
    Parser, attempt, choice,
    error::{ParseError, StreamError},
    many,
    parser::char::{newline, spaces, string},
    stream::{Stream, StreamErrorFor},
    token,
};

pub(crate) const MDD: &str = "mdd";
pub(crate) const CHANGELOG_USERS: &str = "changelog_users";
pub(crate) fn params() -> Vec<String> {
    vec![format!("{MDD}.*.{CHANGELOG_USERS}")]
}

#[derive(Debug)]
enum MddStat {
    /// Changelog stat
    ChangeLog(ChangelogStat),
}

fn target_and_variant<I>() -> impl Parser<I, Output = (Target, TargetVariant)>
where
    I: Stream<Token = char>,
    I::Error: ParseError<I::Token, I::Range, I::Position>,
{
    (
        attempt(string("mdd").skip(till_period())).skip(period()),
        target().skip(period()),
    )
        .and_then(move |(_, x)| -> Result<_, _> {
            let variant = match (&x).try_into() {
                Ok(x) => x,
                Err(e) => return Err(StreamErrorFor::<I>::other(e)),
            };

            Ok((x, variant))
        })
        .message("while parsing target_and_variant")
}

fn table_headers<I>() -> impl Parser<I, Output = ()>
where
    I: Stream<Token = char>,
    I::Error: ParseError<I::Token, I::Range, I::Position>,
{
    (string("ID"), till_newline()).map(|_| ())
}

fn table_rows<I>() -> impl Parser<I, Output = Vec<ChangeLogUser>>
where
    I: Stream<Token = char>,
    I::Error: ParseError<I::Token, I::Range, I::Position>,
{
    many(attempt((
        target(),
        spaces(),
        digits(),
        spaces(),
        token('('),
        digits(),
        token(')'),
        till_newline().skip(newline()),
    )))
    .map(|x: Vec<_>| {
        x.iter()
            .map(|x| ChangeLogUser {
                user: x.0.to_string(),
                index: x.2,
                idle_secs: x.5,
            })
            .collect()
    })
}

fn mdd_stat<I>() -> impl Parser<I, Output = (Param, Option<MddStat>)>
where
    I: Stream<Token = char>,
    I::Error: ParseError<I::Token, I::Range, I::Position>,
{
    choice(((
        param(CHANGELOG_USERS),
        choice((
            attempt(string("not supported").skip(newline())).map(|_| None),
            (
                newline(),
                attempt(string("current_index: ")).or(attempt(string("current index: "))),
                digits(),
                newline(),
                table_headers(),
                newline(),
                table_rows(),
            )
                .map(|(_, _, x, _, _, _, y)| {
                    Some(MddStat::ChangeLog(ChangelogStat {
                        current_index: x,
                        users: y,
                    }))
                }),
        )),
    )
        .message("while parsing changelog"),))
}

pub(crate) fn parse<I>() -> impl Parser<I, Output = Option<Record>>
where
    I: Stream<Token = char>,
    I::Error: ParseError<I::Token, I::Range, I::Position>,
{
    (target_and_variant(), mdd_stat())
        .map(|((target, kind), (param, stat))| {
            stat.map(|stat| match stat {
                MddStat::ChangeLog(value) => TargetStats::Changelog(TargetStat {
                    kind,
                    target,
                    param,
                    value,
                }),
            })
            .map(Record::Target)
        })
        .message("while parsing mdd")
}

#[cfg(test)]
mod tests {
    use combine::{EasyParser, many};
    use insta::assert_debug_snapshot;

    use super::*;

    #[test]
    fn test_mdd_stats() {
        static FIXTURE: &str = include_str!("fixtures/mdd.txt");

        let result: (Vec<_>, _) = many::<Vec<_>, _, _>(parse())
            .easy_parse(FIXTURE)
            .map(|(xs, rest)| (xs.into_iter().flatten().collect::<Vec<_>>(), rest))
            .map_err(|err| err.map_position(|p| p.translate_position(FIXTURE)))
            .unwrap();

        assert_debug_snapshot!(result);
    }

    #[test]
    fn test_mdd_stats_current_index_with_space() {
        let x = "mdd.kd6szbmv-MDT0000.changelog_users=\ncurrent index: 3060451\nID    index (idle seconds)\ncl1   3060451 (1727062)\n";

        let result: (Vec<_>, _) = many::<Vec<_>, _, _>(parse())
            .easy_parse(x)
            .map(|(xs, rest)| (xs.into_iter().flatten().collect::<Vec<_>>(), rest))
            .unwrap();

        assert_eq!(result.0.len(), 1);
        assert_eq!(result.1, "");
    }
}
