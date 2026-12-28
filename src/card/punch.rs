use chrono::{NaiveTime, TimeDelta, Weekday};

use crate::card::Card;
use crate::error::DecoderError;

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
    pub time: NaiveTime,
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
    /// The time of day. An SI-Card5 only stores a 12-hour time, so that 15:00 is read as 03:00.
    #[must_use]
    pub const fn time(&self) -> NaiveTime {
        match self {
            Self::Normal(punch) => punch.time,
            Self::SubSecond(punch) => punch.time,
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
    /// that punches were not received.
    pub backup_address: u32,
}

const HALF_DAY_SECONDS: u16 = 12 * 60 * 60;

/// Decodes the seconds since midnight or noon. Unused records contain no time.
pub fn decode_half_day_time(data: [u8; 2]) -> Result<Option<NaiveTime>, DecoderError> {
    const EMPTY: u16 = 0xeeee;

    match u16::from_be_bytes(data) {
        EMPTY => Ok(None),
        seconds if seconds < HALF_DAY_SECONDS => Ok(NaiveTime::from_num_seconds_from_midnight_opt(
            seconds.into(),
            0,
        )),
        seconds => Err(DecoderError::InvalidPunchTime(seconds)),
    }
}

/// What all four byte records have in common: `[date, code or subseconds, time high, time low]`.
struct Timestamp {
    time: NaiveTime,
    day_of_week: Option<DayOfWeek>,
    week_counter: Option<WeekCounter>,
}

impl Timestamp {
    fn decode([date, _, time_high, time_low]: [u8; 4]) -> Result<Option<Self>, DecoderError> {
        let Some(mut time) = decode_half_day_time([time_high, time_low])? else {
            return Ok(None);
        };
        if date & 1 == 1 {
            time += TimeDelta::seconds(HALF_DAY_SECONDS.into());
        }

        Ok(Some(Self {
            time,
            day_of_week: match date >> 1 & 0b111 {
                0 => Some(DayOfWeek::Sunday),
                1 => Some(DayOfWeek::Monday),
                2 => Some(DayOfWeek::Tuesday),
                3 => Some(DayOfWeek::Wednesday),
                4 => Some(DayOfWeek::Thursday),
                5 => Some(DayOfWeek::Friday),
                6 => Some(DayOfWeek::Saturday),
                _ => None,
            },
            week_counter: Some(match date >> 4 & 0b11 {
                0 => WeekCounter::First,
                1 => WeekCounter::Second,
                2 => WeekCounter::Third,
                _ => WeekCounter::Fourth,
            }),
        }))
    }
}

impl Punch {
    pub(crate) fn decode(data: [u8; 4]) -> Result<Option<Self>, DecoderError> {
        Ok(Timestamp::decode(data)?.map(|timestamp| Self {
            time: timestamp.time,
            day_of_week: timestamp.day_of_week,
            week_counter: timestamp.week_counter,
            code: u16::from(data[0] >> 6) << 8 | u16::from(data[1]),
        }))
    }
}

impl SubSecondPunch {
    pub(crate) fn decode(data: [u8; 4]) -> Result<Option<Self>, DecoderError> {
        const NANOSECONDS_PER_TICK: i64 = 1_000_000_000 / 256;

        Ok(Timestamp::decode(data)?.map(|timestamp| Self {
            time: timestamp.time
                + TimeDelta::nanoseconds(i64::from(data[1]) * NANOSECONDS_PER_TICK),
            day_of_week: timestamp.day_of_week,
            week_counter: timestamp.week_counter,
        }))
    }
}

impl StartOrFinishPunch {
    pub(crate) fn decode(data: [u8; 4]) -> Result<Option<Self>, DecoderError> {
        Ok(if data[0] & 0b1000_0000 == 0 {
            Punch::decode(data)?.map(Self::Normal)
        } else {
            SubSecondPunch::decode(data)?.map(Self::SubSecond)
        })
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
            let punch = Punch::decode([value << 1, 31, 0, 0]).unwrap().unwrap();
            assert_eq!(punch.day_of_week, day_of_week, "{value}");
        }
    }

    #[test]
    fn code_above_255() {
        let punch = Punch::decode([0b1101_0111, 0xff, 0xa8, 0xbf]).unwrap();

        assert_eq!(
            punch,
            Some(Punch {
                time: NaiveTime::from_hms_opt(23, 59, 59).unwrap(),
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
            punch.unwrap().unwrap().time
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
    fn invalid_time() {
        assert_eq!(
            Punch::decode([0, 31, 0xa8, 0xc0]),
            Err(DecoderError::InvalidPunchTime(43200))
        );
        assert_eq!(Punch::decode([0xee; 4]), Ok(None));
    }
}
