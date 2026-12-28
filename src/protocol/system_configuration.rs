use std::time::Duration;

use bitflags::bitflags;
use chrono::NaiveDate;

use crate::protocol::Block;

/// The settings and the state of a station.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SystemConfiguration {
    /// The serial number of the station.
    pub serial_number: u32,
    /// The firmware version, which consists of ASCII digits.
    pub firmware: [u8; 3],
    /// When the station was produced, if known.
    pub build_date: Option<NaiveDate>,
    /// The hardware of the station.
    pub model: Model,
    /// The size of the backup memory.
    pub mem_kilobytes: u8,
    /// When the battery was changed, if known.
    pub battery_date: Option<NaiveDate>,
    /// The capacity of a new battery.
    pub battery_capacity_milliampere_hour: u32,
    /// The address of the first unused byte in the backup memory.
    pub backup_pointer: u32,
    /// The blocks of SI-Card6 which the station sends if it sends out card data on its own.
    ///
    /// The station interprets no blocks as the first, seventh and eighth one. If all blocks are set,
    /// it treats each SI-Card6 like an SI-Card6*.
    pub si6_card_blocks: Si6CardBlocks,
    /// The radio channel.
    pub srr_channel: SrrChannel,
    /// How much of the battery's capacity was used.
    pub used_battery_capacity_percentage: f64,
    /// Whether the oldest data in the backup memory was overwritten.
    pub memory_overflow: bool,
    /// The voltage of the battery.
    pub battery_voltage: f64,
    /// The program of the station.
    pub station_program: StationProgram,
    /// The purpose of the station.
    pub mode: StationMode,
    /// The code number of the station.
    pub station_code: u16,
    /// How the station signals a successful punch.
    pub punch_feedback: PunchFeedback,
    /// How the station communicates.
    pub protocol_configuration: ProtocolConfiguration,
    /// When the station wakes up on its own, if known.
    pub wakeup_date: Option<NaiveDate>,
    /// How long the station stays active after the last punch.
    pub active_duration: Duration,
}

bitflags! {
    /// A set of memory blocks of an SI-Card6.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Si6CardBlocks: u8 {
        #[allow(missing_docs)]
        const FIRST =   0b0000_0001;
        #[allow(missing_docs)]
        const SECOND =  0b0000_0010;
        #[allow(missing_docs)]
        const THIRD =   0b0000_0100;
        #[allow(missing_docs)]
        const FOURTH =  0b0000_1000;
        #[allow(missing_docs)]
        const FIFTH =   0b0001_0000;
        #[allow(missing_docs)]
        const SIXTH =   0b0010_0000;
        #[allow(missing_docs)]
        const SEVENTH = 0b0100_0000;
        #[allow(missing_docs)]
        const EIGHTH =  0b1000_0000;
    }
}

bitflags! {
    /// How a station signals a successful punch.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct PunchFeedback: u8 {
        /// The station flashes.
        const OPTICAL = 0b0000_0001;
        /// The station beeps.
        const AUDIBLE = 0b0000_0100;
    }
}

bitflags! {
    /// How a station communicates.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ProtocolConfiguration: u8 {
        /// The station uses the extended protocol, which is required by this crate.
        const EXTENDED_PROTOCOL =   0b0000_0001;
        /// The station sends out punches or card data on its own.
        const AUTO_SEND_OUT =       0b0000_0010;
        /// The station announces cards, but waits for their data to be requested.
        const HANDSHAKE =           0b0000_0100;
        /// The station is protected by a password.
        const PASSWORD_ACCESS =     0b0001_0000;
        /// The station reads out the card after each punch.
        const READ_OUT =            0b1000_0000;
    }
}

/// Defines an enum whose values are identified by a number, without failing on unknown ones.
macro_rules! numbered_enum {
    ($(#[$meta:meta])* $name:ident: $repr:ty { $($(#[$variant_meta:meta])* $variant:ident = $value:literal,)* }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[non_exhaustive]
        pub enum $name {
            $($(#[$variant_meta])* $variant,)*
            /// A value this crate does not know.
            Unknown($repr),
        }

        impl From<$repr> for $name {
            fn from(value: $repr) -> Self {
                match value {
                    $($value => Self::$variant,)*
                    unknown => Self::Unknown(unknown),
                }
            }
        }
    };
}

numbered_enum! {
    /// The hardware of a station.
    #[allow(missing_docs)]
    Model: u16 {
        SRRDongle = 0x6F21,
        BSF3 = 0x8003,
        BSF4 = 0x8004,
        BSM4RS232 = 0x8084,
        BSM6RS232 = 0x8086,
        BSF5 = 0x8115,
        BSF7V1 = 0x8117,
        BSF8V1 = 0x8118,
        BSF6 = 0x8146,
        BSF7Master = 0x8187,
        BSF8Master = 0x8188,
        BSF7V2 = 0x8197,
        BSF8V2 = 0x8198,
        BSM7RS232 = 0x9197,
        BSM8SRR = 0x9198,
        BS7S = 0x9597,
        BS11BL = 0x9D9A,
        BS7P = 0xB197,
        BS7GSM = 0xB897,
        BS11BS = 0xCD9B,
    }
}

numbered_enum! {
    /// The radio channel of a station.
    #[allow(missing_docs)]
    SrrChannel: u8 {
        Red = 0x00,
        Blue = 0x01,
    }
}

numbered_enum! {
    /// The purpose of a station.
    #[allow(missing_docs)]
    StationMode: u8 {
        SIACSpecial = 0x01,
        Control = 0x02,
        Start = 0x03,
        Finish = 0x04,
        Readout = 0x05,
        ClearOld = 0x06,
        Clear = 0x07,
        Check = 0x0A,
        PrintOut = 0x0B,
        StartTrigger = 0x0C,
        FinishTrigger = 0x0D,
        BeaconControl = 0x12,
        BeaconStart = 0x13,
        BeaconFinish = 0x14,
        BeaconReadout = 0x15,
    }
}

/// The program of a station.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(missing_docs)]
pub enum StationProgram {
    Competition,
    Training,
}

impl SystemConfiguration {
    /// Decodes the first 128 bytes of the system memory.
    pub(crate) fn decode(data: &Block) -> Self {
        let used_battery_capacity = u32::from_be_bytes([0, data[0x35], data[0x36], data[0x37]]);

        Self {
            serial_number: u32::from_be_bytes([data[0x00], data[0x01], data[0x02], data[0x03]]),
            firmware: [data[0x05], data[0x06], data[0x07]],
            build_date: decode_date([data[0x08], data[0x09], data[0x0a]]),
            model: u16::from_be_bytes([data[0x0b], data[0x0c]]).into(),
            mem_kilobytes: data[0x0d],
            battery_date: decode_date([data[0x15], data[0x16], data[0x17]]),
            // It is stored in milliampere seconds.
            battery_capacity_milliampere_hour: u32::from_be_bytes([
                data[0x18], data[0x19], data[0x1a], data[0x1b],
            ]) / 3600,
            backup_pointer: u32::from_be_bytes([data[0x1c], data[0x1d], data[0x21], data[0x22]]),
            si6_card_blocks: Si6CardBlocks::from_bits_retain(data[0x33]),
            srr_channel: data[0x34].into(),
            used_battery_capacity_percentage: f64::from(used_battery_capacity) * 2.778e-5,
            memory_overflow: data[0x3d] != 0,
            battery_voltage: f64::from(u16::from_be_bytes([data[0x50], data[0x51]])) * 5.0
                / 65536.0,
            station_program: if data[0x70] & 0b0010_0000 == 0 {
                StationProgram::Competition
            } else {
                StationProgram::Training
            },
            mode: data[0x71].into(),
            // The two most significant bits are stored along with the feedback.
            station_code: u16::from(data[0x73] >> 6) << 8 | u16::from(data[0x72]),
            punch_feedback: PunchFeedback::from_bits_truncate(data[0x73]),
            protocol_configuration: ProtocolConfiguration::from_bits_retain(data[0x74]),
            wakeup_date: decode_date([data[0x75], data[0x76], data[0x77]]),
            active_duration: Duration::from_secs(
                60 * u64::from(u16::from_be_bytes([data[0x7e], data[0x7f]])),
            ),
        }
    }
}

/// Stations without a battery, for example, don't necessarily contain valid dates.
fn decode_date([year, month, day]: [u8; 3]) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(2000 + i32::from(year), month.into(), day.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_multi_byte_values() {
        let mut data = [0; 128];
        data[0x08..0x0d].copy_from_slice(&[18, 10, 15, 0x91, 0x97]);
        data[0x18..0x1c].copy_from_slice(&[0x00, 0x36, 0xee, 0x80]);
        data[0x1c..0x23].copy_from_slice(&[0x00, 0x01, 9, 9, 9, 0x02, 0x03]);
        data[0x35..0x38].copy_from_slice(&[0x12, 0x34, 0x56]);
        data[0x50..0x52].copy_from_slice(&[0xb0, 0x00]);
        data[0x71..0x75].copy_from_slice(&[0x05, 0x1f, 0b0100_0101, 0b1000_0101]);
        data[0x7e..0x80].copy_from_slice(&[0x16, 0x7f]);

        let configuration = SystemConfiguration::decode(&data);

        assert_eq!(
            configuration.build_date,
            NaiveDate::from_ymd_opt(2018, 10, 15)
        );
        assert_eq!(configuration.model, Model::BSM7RS232);
        assert_eq!(configuration.battery_capacity_milliampere_hour, 1000);
        assert_eq!(configuration.backup_pointer, 0x0001_0203);
        let used = configuration.used_battery_capacity_percentage;
        assert!((used - 33.143).abs() < 0.001, "{used}");
        let voltage = configuration.battery_voltage;
        assert!((voltage - 3.4375).abs() < f64::EPSILON, "{voltage}");
        assert_eq!(configuration.mode, StationMode::Readout);
        assert_eq!(configuration.station_code, 287);
        assert_eq!(configuration.punch_feedback, PunchFeedback::all());
        assert_eq!(
            configuration.protocol_configuration,
            ProtocolConfiguration::EXTENDED_PROTOCOL
                | ProtocolConfiguration::HANDSHAKE
                | ProtocolConfiguration::READ_OUT
        );
        assert_eq!(configuration.active_duration.as_secs(), 5759 * 60);
    }

    #[test]
    fn decodes_each_value_from_its_position() {
        let mut data = std::array::from_fn(|index| u8::try_from(index).unwrap());
        // Bytes 21 to 23 and 117 to 119 are not valid dates.
        data[0x16..0x18].copy_from_slice(&[11, 12]);
        data[0x76..0x78].copy_from_slice(&[1, 2]);

        let configuration = SystemConfiguration::decode(&data);

        assert_eq!(configuration.serial_number, 0x0001_0203);
        assert_eq!(configuration.firmware, [5, 6, 7]);
        assert_eq!(
            configuration.build_date,
            NaiveDate::from_ymd_opt(2008, 9, 10)
        );
        assert_eq!(configuration.model, Model::Unknown(0x0b0c));
        assert_eq!(configuration.mem_kilobytes, 0x0d);
        assert_eq!(
            configuration.battery_date,
            NaiveDate::from_ymd_opt(2021, 11, 12)
        );
        assert_eq!(
            configuration.battery_capacity_milliampere_hour,
            0x1819_1a1b / 3600
        );
        assert_eq!(configuration.backup_pointer, 0x1c1d_2122);
        assert_eq!(configuration.si6_card_blocks.bits(), 0x33);
        assert_eq!(configuration.srr_channel, SrrChannel::Unknown(0x34));
        assert!(configuration.memory_overflow);
        assert_eq!(configuration.station_program, StationProgram::Training);
        assert_eq!(configuration.mode, StationMode::Unknown(0x71));
        assert_eq!(configuration.station_code, 0x0172);
        assert_eq!(configuration.protocol_configuration.bits(), 0x74);
        assert_eq!(
            configuration.wakeup_date,
            NaiveDate::from_ymd_opt(2117, 1, 2)
        );

        let configuration = SystemConfiguration::decode(&[0; 128]);
        assert!(!configuration.memory_overflow);
        assert_eq!(configuration.station_program, StationProgram::Competition);
        assert_eq!(configuration.srr_channel, SrrChannel::Red);
    }

    #[test]
    fn unknown_values_are_no_errors() {
        let configuration = SystemConfiguration::decode(&[0xff; 128]);

        assert_eq!(configuration.model, Model::Unknown(0xffff));
        assert_eq!(configuration.mode, StationMode::Unknown(0xff));
        assert_eq!(configuration.srr_channel, SrrChannel::Unknown(0xff));
        assert_eq!(configuration.build_date, None);
        assert_eq!(configuration.battery_date, None);
        assert_eq!(configuration.wakeup_date, None);
    }
}
