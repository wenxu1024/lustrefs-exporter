// Copyright (c) 2021 DDN. All rights reserved.
// Use of this source code is governed by a MIT-style
// license that can be found in the LICENSE file.

use crate::{
    QuotaKind, QuotaStatsOsd,
    base_parsers::{digits, param, period, target, till_newline, till_period},
    brw_stats_parser::brw_stats,
    quota::quota_parser::quota_stats_osd,
    stats_parser::stats,
    types::{BrwStats, Param, Record, Stat, Target, TargetStat, TargetStats, TargetVariant},
};
use combine::{
    Parser, attempt, choice,
    error::{ParseError, StreamError},
    parser::char::{newline, string},
    stream::{Stream, StreamErrorFor},
};

/// Parses quota stats, handling the "not supported" response that some
/// Lustre versions return for quota params on certain targets (e.g. MGS).
fn quota_or_not_supported<I>(
    kind: QuotaKind,
) -> impl Parser<I, Output = Option<OsdStat>>
where
    I: Stream<Token = char>,
    I::Error: ParseError<I::Token, I::Range, I::Position>,
{
    choice((
        attempt(string("not supported").skip(newline())).map(|_| None),
        quota_stats_osd().map(move |stats| {
            Some(OsdStat::QuotaStats(QuotaStatsOsd {
                kind,
                stats,
            }))
        }),
    ))
}

pub(crate) const OSD: &str = "osd";
pub(crate) const FILES_FREE: &str = "filesfree";
pub(crate) const FILES_TOTAL: &str = "filestotal";
pub(crate) const KBYTES_AVAIL: &str = "kbytesavail";
pub(crate) const KBYTES_FREE: &str = "kbytesfree";
pub(crate) const KBYTES_TOTAL: &str = "kbytestotal";
pub(crate) const FS_TYPE: &str = "fstype";

pub(crate) const BRW_STATS: &str = "brw_stats";
pub(crate) const STATS: &str = "stats";

pub(crate) const QUOTA_ACCT_GRP: &str = "quota_slave.acct_group";
pub(crate) const QUOTA_ACCT_USR: &str = "quota_slave.acct_user";
pub(crate) const QUOTA_ACCT_PRJ: &str = "quota_slave.acct_project";

pub(crate) fn params() -> Vec<String> {
    vec![
        format!("osd-*.*.{STATS}"),
        format!("osd-*.*.{FILES_FREE}"),
        format!("osd-*.*.{FILES_TOTAL}"),
        format!("osd-*.*.{FS_TYPE}"),
        format!("osd-*.*.{KBYTES_AVAIL}"),
        format!("osd-*.*.{KBYTES_FREE}"),
        format!("osd-*.*.{KBYTES_TOTAL}"),
        format!("osd-*.*.{BRW_STATS}"),
        format!("osd-*.*.{QUOTA_ACCT_GRP}"),
        format!("osd-*.*.{QUOTA_ACCT_USR}"),
        format!("osd-*.*.{QUOTA_ACCT_PRJ}"),
    ]
}

#[derive(Debug)]
enum OsdStat {
    /// Available inodes
    FilesFree(u64),
    /// Total inodes
    FilesTotal(u64),
    /// Type of target
    FsType(String),
    /// Available disk space
    KBytesAvail(u64),
    /// Free disk space
    KBytesFree(u64),
    /// Total disk space
    KBytesTotal(u64),
    BrwStats(Vec<BrwStats>),
    QuotaStats(QuotaStatsOsd),
    /// Generic OSD statistics (performance counters, operation counts)
    Stats(Vec<Stat>),
}

fn target_and_variant<I>() -> impl Parser<I, Output = (Target, TargetVariant)>
where
    I: Stream<Token = char>,
    I::Error: ParseError<I::Token, I::Range, I::Position>,
{
    (
        attempt(string("osd-").skip(till_period())).skip(period()),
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

fn osd_stat<I>() -> impl Parser<I, Output = (Param, Option<OsdStat>)>
where
    I: Stream<Token = char>,
    I::Error: ParseError<I::Token, I::Range, I::Position>,
{
    choice((
        (param(STATS), stats().map(OsdStat::Stats))
            .map(|(p, s)| (p, Some(s))),
        (param(BRW_STATS), brw_stats().map(OsdStat::BrwStats))
            .map(|(p, s)| (p, Some(s))),
        (
            param(FILES_FREE),
            digits().skip(newline()).map(OsdStat::FilesFree),
        )
            .map(|(p, s)| (p, Some(s)))
            .message("while parsing files free"),
        (
            param(FILES_TOTAL),
            digits().skip(newline()).map(OsdStat::FilesTotal),
        )
            .map(|(p, s)| (p, Some(s)))
            .message("while parsing files total"),
        (
            param(FS_TYPE),
            till_newline().skip(newline()).map(OsdStat::FsType),
        )
            .map(|(p, s)| (p, Some(s)))
            .message("while parsing fs type"),
        (
            param(KBYTES_AVAIL),
            digits().skip(newline()).map(OsdStat::KBytesAvail),
        )
            .map(|(p, s)| (p, Some(s))),
        (
            param(KBYTES_FREE),
            digits().skip(newline()).map(OsdStat::KBytesFree),
        )
            .map(|(p, s)| (p, Some(s))),
        (
            param(KBYTES_TOTAL),
            digits().skip(newline()).map(OsdStat::KBytesTotal),
        )
            .map(|(p, s)| (p, Some(s))),
        (
            param(QUOTA_ACCT_GRP),
            quota_or_not_supported(QuotaKind::Grp),
        ),
        (
            param(QUOTA_ACCT_PRJ),
            quota_or_not_supported(QuotaKind::Prj),
        ),
        (
            param(QUOTA_ACCT_USR),
            quota_or_not_supported(QuotaKind::Usr),
        ),
    ))
}

pub(crate) fn parse<I>() -> impl Parser<I, Output = Option<Record>>
where
    I: Stream<Token = char>,
    I::Error: ParseError<I::Token, I::Range, I::Position>,
{
    (target_and_variant(), osd_stat())
        .map(|((target, kind), (param, stat))| {
            stat.map(|stat| match stat {
                OsdStat::Stats(value) => TargetStats::Stats(TargetStat {
                    kind,
                    target: target.clone(),
                    param: param.clone(),
                    value,
                }),
                OsdStat::FilesFree(value) => TargetStats::FilesFree(TargetStat {
                    kind,
                    target: target.clone(),
                    param: param.clone(),
                    value,
                }),
                OsdStat::FilesTotal(value) => TargetStats::FilesTotal(TargetStat {
                    kind,
                    target: target.clone(),
                    param: param.clone(),
                    value,
                }),
                OsdStat::FsType(value) => TargetStats::FsType(TargetStat {
                    kind,
                    target: target.clone(),
                    param: param.clone(),
                    value,
                }),
                OsdStat::KBytesAvail(value) => TargetStats::KBytesAvail(TargetStat {
                    kind,
                    target: target.clone(),
                    param: param.clone(),
                    value,
                }),
                OsdStat::KBytesFree(value) => TargetStats::KBytesFree(TargetStat {
                    kind,
                    target: target.clone(),
                    param: param.clone(),
                    value,
                }),
                OsdStat::KBytesTotal(value) => TargetStats::KBytesTotal(TargetStat {
                    kind,
                    target: target.clone(),
                    param: param.clone(),
                    value,
                }),
                OsdStat::BrwStats(value) => TargetStats::BrwStats(TargetStat {
                    kind,
                    target: target.clone(),
                    param: param.clone(),
                    value,
                }),
                OsdStat::QuotaStats(value) => TargetStats::QuotaStatsOsd(TargetStat {
                    kind,
                    target: target.clone(),
                    param: param.clone(),
                    value,
                }),
            })
        })
        .map(|x| x.map(Record::Target))
        .message("while parsing osd")
}

#[cfg(test)]
mod tests {
    use combine::{EasyParser, many};
    use insta::assert_debug_snapshot;

    use super::*;

    #[test]
    fn test_osd_stats() {
        static FIXTURE: &str = include_str!("fixtures/osd.txt");

        let result: (Vec<_>, _) = many::<Vec<_>, _, _>(parse())
            .easy_parse(FIXTURE)
            .map(|(xs, rest)| (xs.into_iter().flatten().collect::<Vec<_>>(), rest))
            .map_err(|err| err.map_position(|p| p.translate_position(FIXTURE)))
            .unwrap();

        assert_debug_snapshot!(result);
    }

    #[test]
    fn test_osd_active_stats() {
        static FIXTURE: &str = include_str!("fixtures/osd_active.txt");

        let result: (Vec<_>, _) = many::<Vec<_>, _, _>(parse())
            .easy_parse(FIXTURE)
            .map(|(xs, rest)| (xs.into_iter().flatten().collect::<Vec<_>>(), rest))
            .map_err(|err| err.map_position(|p| p.translate_position(FIXTURE)))
            .unwrap();

        assert_debug_snapshot!(result);
    }

    #[test]
    fn test_quota_not_supported() {
        let x = "osd-ldiskfs.MGS.quota_slave.acct_project=not supported\nosd-ldiskfs.MGS.filesfree=32531\n";

        let result: (Vec<_>, _) = many::<Vec<_>, _, _>(parse())
            .easy_parse(x)
            .map(|(xs, rest)| (xs.into_iter().flatten().collect::<Vec<_>>(), rest))
            .unwrap();

        // The "not supported" line should be skipped, only filesfree parsed
        assert_eq!(result.0.len(), 1);
        assert_eq!(result.1, "");
    }
}
