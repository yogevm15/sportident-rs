use chrono::{NaiveTime, TimeDelta, Weekday};

use crate::card::Card;

/// The weekday of a punch.
#[derive(Debug, PartialEq, Eq, Ord, PartialOrd, Copy, Clone, Hash)]
#[allow(missing_docs)]
pub enum DayOfWeek {
    Monday = 0,
    Tuesday = 1,
    Wednesday = 2,
    Thursday = 3,
    Friday = 4,
    Saturday = 5,
    Sunday = 6,
}

impl From<DayOfWeek> for Weekday {
    fn from(day: DayOfWeek) -> Self {
        match day {
            DayOfWeek::Monday => Self::Mon,
            DayOfWeek::Tuesday => Self::Tue,
            DayOfWeek::Wednesday => Self::Wed,
            DayOfWeek::Thursday => Self::Thu,
            DayOfWeek::Friday => Self::Fri,
            DayOfWeek::Saturday => Self::Sat,
            DayOfWeek::Sunday => Self::Sun,
        }
    }
}

/// The week of a punch, relative to the other punches. It starts over after four weeks.
#[derive(Debug, PartialEq, Eq, Ord, PartialOrd, Copy, Clone, Hash)]
#[allow(missing_docs)]
pub enum WeekCounter {
    First = 0,
    Second = 1,
    Third = 2,
    Fourth = 3,
}

/// A punch at a station with a known code number.
#[derive(Debug, PartialEq, Eq, Ord, PartialOrd, Clone)]
pub struct Punch {
    /// The time of day. An SI-Card5 only stores a 12-hour time, so that 15:00 is read as 03:00.
    ///
    /// It is `None` if the card contains none, or one that does not exist. This is always the case for
    /// the punches 31 to 36 of an SI-Card5, which has no space for their times.
    pub time: Option<NaiveTime>,
    /// The weekday. An SI-Card5 does not store it.
    pub day_of_week: Option<DayOfWeek>,
    /// The week. An SI-Card5 does not store it.
    pub week_counter: Option<WeekCounter>,
    /// The code number of the station.
    pub code: u16,
}

/// A punch without the code number of the station.
///
/// Stations that are configured to do so store the fraction of the second in its place. An SI-Card5
/// has no space for the code number of the start and the finish.
#[derive(Debug, PartialEq, Eq, Ord, PartialOrd, Clone)]
pub struct SubSecondPunch {
    /// The time of day, with a resolution of 1/256 seconds.
    ///
    /// An SI-Card5 only stores a 12-hour time, so that 15:00 is read as 03:00. Any fraction of a
    /// second is ignored, as it can't be distinguished from the time of the check punch.
    pub time: NaiveTime,
    /// The weekday. An SI-Card5 does not store it.
    pub day_of_week: Option<DayOfWeek>,
    /// The week. An SI-Card5 does not store it.
    pub week_counter: Option<WeekCounter>,
}

/// A punch at a start or finish station.
#[derive(Debug, PartialEq, Eq, Ord, PartialOrd, Clone)]
pub enum StartOrFinishPunch {
    /// The card contains the code number of the station.
    Normal(Punch),
    /// The card does not contain the code number of the station.
    SubSecond(SubSecondPunch),
}

impl StartOrFinishPunch {
    /// The time of day, if it is known. An SI-Card5 only stores a 12-hour time, so that 15:00 is read
    /// as 03:00.
    #[must_use]
    pub const fn time(&self) -> Option<NaiveTime> {
        match self {
            Self::Normal(punch) => punch.time,
            Self::SubSecond(punch) => Some(punch.time),
        }
    }

    /// The weekday. An SI-Card5 does not store it.
    #[must_use]
    pub const fn day_of_week(&self) -> Option<DayOfWeek> {
        match self {
            Self::Normal(punch) => punch.day_of_week,
            Self::SubSecond(punch) => punch.day_of_week,
        }
    }

    /// The week. An SI-Card5 does not store it.
    #[must_use]
    pub const fn week_counter(&self) -> Option<WeekCounter> {
        match self {
            Self::Normal(punch) => punch.week_counter,
            Self::SubSecond(punch) => punch.week_counter,
        }
    }

    /// The code number of the station, if the card contains it.
    #[must_use]
    pub const fn code(&self) -> Option<u16> {
        match self {
            Self::Normal(punch) => Some(punch.code),
            Self::SubSecond(_) => None,
        }
    }
}

/// A punch that was transmitted by the station right when it happened.
#[derive(Debug, PartialEq, Eq, Ord, PartialOrd, Clone)]
pub struct CardPunch {
    /// When the punch happened.
    pub punch: SubSecondPunch,
    /// The card, or `None` if the station was activated by an external trigger like a light beam.
    pub card: Option<Card>,
    /// The code number of the station that recorded the punch.
    pub station_code: u16,
    /// Where the station stored the punch in its backup memory.
    ///
    /// It increases by the size of a record with each punch until it starts over, so gaps reveal
    /// that punches were not received. Punches which a SIAC transmitted by radio don't contain it.
    pub backup_address: Option<u32>,
}

const HALF_DAY_SECONDS: u16 = 12 * 60 * 60;

/// Decodes the seconds since midnight or noon, unless there are none or too many.
pub fn decode_half_day_time(data: [u8; 2]) -> Option<NaiveTime> {
    let seconds = u16::from_be_bytes(data);
    (seconds < HALF_DAY_SECONDS)
        .then(|| NaiveTime::from_num_seconds_from_midnight_opt(seconds.into(), 0))
        .flatten()
}

/// Whether a record was never written, or cleared.
fn is_empty(record: &[u8]) -> bool {
    // Zeros would be a punch at the code number 0, which does not exist.
    [0xee, 0xff, 0x00]
        .iter()
        .any(|empty| record.iter().all(|byte| byte == empty))
}

/// Decodes the time of a record `[date, code or subseconds, time high, time low]`.
fn decode_time([date, _, time_high, time_low]: [u8; 4]) -> Option<NaiveTime> {
    let time = decode_half_day_time([time_high, time_low])?;
    Some(if date & 1 == 1 {
        time + TimeDelta::seconds(HALF_DAY_SECONDS.into())
    } else {
        time
    })
}

const fn decode_day_of_week(date: u8) -> Option<DayOfWeek> {
    match date >> 1 & 0b111 {
        0 => Some(DayOfWeek::Sunday),
        1 => Some(DayOfWeek::Monday),
        2 => Some(DayOfWeek::Tuesday),
        3 => Some(DayOfWeek::Wednesday),
        4 => Some(DayOfWeek::Thursday),
        5 => Some(DayOfWeek::Friday),
        6 => Some(DayOfWeek::Saturday),
        _ => None,
    }
}

const fn decode_week_counter(date: u8) -> WeekCounter {
    match date >> 4 & 0b11 {
        0 => WeekCounter::First,
        1 => WeekCounter::Second,
        2 => WeekCounter::Third,
        _ => WeekCounter::Fourth,
    }
}

impl Punch {
    /// Decodes a record, unless it is empty.
    pub(crate) fn decode(data: [u8; 4]) -> Option<Self> {
        if is_empty(&data) {
            return None;
        }

        let time = decode_time(data);
        Some(Self {
            time,
            // Without a valid time, the date can't be trusted either.
            day_of_week: time.and_then(|_| decode_day_of_week(data[0])),
            week_counter: time.map(|_| decode_week_counter(data[0])),
            code: u16::from(data[0] >> 6) << 8 | u16::from(data[1]),
        })
    }

    /// Decodes a record of an SI-Card5, unless it is empty.
    pub(crate) fn decode_si5([code, time_high, time_low]: [u8; 3]) -> Option<Self> {
        (!is_empty(&[code, time_high, time_low])).then(|| Self {
            time: decode_half_day_time([time_high, time_low]),
            ..Self::untimed(code)
        })
    }

    /// A punch of which an SI-Card5 only contains the code number.
    pub(crate) const fn untimed(code: u8) -> Self {
        Self {
            time: None,
            day_of_week: None,
            week_counter: None,
            code: code as u16,
        }
    }
}

impl SubSecondPunch {
    /// Decodes a record, unless it does not contain a valid time.
    pub(crate) fn decode(data: [u8; 4]) -> Option<Self> {
        const NANOSECONDS_PER_TICK: i64 = 1_000_000_000 / 256;

        Some(Self {
            time: decode_time(data)?
                + TimeDelta::nanoseconds(i64::from(data[1]) * NANOSECONDS_PER_TICK),
            day_of_week: decode_day_of_week(data[0]),
            week_counter: Some(decode_week_counter(data[0])),
        })
    }
}

impl StartOrFinishPunch {
    /// Decodes a record, unless it is empty.
    pub(crate) fn decode(data: [u8; 4]) -> Option<Self> {
        if is_empty(&data) {
            None
        } else if data[0] & 0b1000_0000 == 0 {
            Punch::decode(data).map(Self::Normal)
        } else {
            SubSecondPunch::decode(data).map(Self::SubSecond)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_of_week() {
        for (value, day_of_week) in [
            (0, Some(DayOfWeek::Sunday)),
            (1, Some(DayOfWeek::Monday)),
            (2, Some(DayOfWeek::Tuesday)),
            (3, Some(DayOfWeek::Wednesday)),
            (4, Some(DayOfWeek::Thursday)),
            (5, Some(DayOfWeek::Friday)),
            (6, Some(DayOfWeek::Saturday)),
            (7, None),
        ] {
            let punch = Punch::decode([value << 1, 31, 0, 0]).unwrap();
            assert_eq!(punch.day_of_week, day_of_week, "{value}");
        }
    }

    #[test]
    fn code_above_255() {
        let punch = Punch::decode([0b1101_0111, 0xff, 0xa8, 0xbf]);

        assert_eq!(
            punch,
            Some(Punch {
                time: NaiveTime::from_hms_opt(23, 59, 59),
                day_of_week: Some(DayOfWeek::Wednesday),
                week_counter: Some(WeekCounter::Second),
                code: 1023,
            })
        );
    }

    #[test]
    fn subseconds_are_exact() {
        let time = |ticks| {
            let punch = SubSecondPunch::decode([0b1000_0000, ticks, 0, 1]);
            punch.unwrap().time
        };

        assert_eq!(
            time(128),
            NaiveTime::from_hms_milli_opt(0, 0, 1, 500).unwrap()
        );
        assert_eq!(
            time(255),
            NaiveTime::from_hms_nano_opt(0, 0, 1, 996_093_750).unwrap()
        );
    }

    #[test]
    fn invalid_or_missing_time() {
        for data in [[0x02, 110, 0xa8, 0xc0], [0x35, 110, 0xee, 0xee]] {
            let punch = Punch::decode(data).unwrap();
            assert_eq!(punch, Punch::untimed(110));
        }
        assert_eq!(SubSecondPunch::decode([0x82, 0, 0xa8, 0xc0]), None);
    }

    #[test]
    fn empty_records() {
        for empty in [0xee, 0xff, 0x00] {
            assert_eq!(Punch::decode([empty; 4]), None);
            assert_eq!(StartOrFinishPunch::decode([empty; 4]), None);
            assert_eq!(Punch::decode_si5([empty; 3]), None);
        }
    }
}
