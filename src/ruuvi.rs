use std::{collections::HashSet, fmt};

use bluer::{
    Address, DeviceEvent,
    monitor::{Monitor, MonitorEvent, Pattern, RssiSamplingPeriod},
};
use futures::StreamExt;
use jiff::{Timestamp, Unit, ZonedDateTime, tz::TimeZone};

const RUUVI_MANUFACTURER_ID: u16 = 0x0499;

pub async fn scan() -> bluer::Result<()> {
    let data_type: u8 = 0xff; // Manufacturer specific data
    let start_position: u8 = 0x00;
    let content: Vec<u8> = RUUVI_MANUFACTURER_ID.to_le_bytes().to_vec();

    let pattern = Pattern {
        data_type,
        start_position,
        content,
    };

    let session = bluer::Session::new().await?;

    let adapter = session.default_adapter().await?;

    adapter.set_powered(true).await?;

    let mm = adapter.monitor().await?;
    let mut monitor_handle = mm
        .register(Monitor {
            monitor_type: bluer::monitor::Type::OrPatterns,
            rssi_low_threshold: None,
            rssi_high_threshold: None,
            rssi_low_timeout: None,
            rssi_high_timeout: None,
            rssi_sampling_period: Some(RssiSamplingPeriod::First),
            patterns: Some(vec![pattern]),
            ..Default::default()
        })
        .await?;

    let mut devices: HashSet<Address> = HashSet::new();

    while let Some(mevt) = &monitor_handle.next().await {
        if let MonitorEvent::DeviceFound(devid) = mevt
            && devices.insert(devid.device)
        {
            let ts = now();
            println!("{ts}: Discovered device {devid:?}");
            let dev = adapter.device(devid.device)?;
            tokio::spawn(async move {
                let address = dev.address().to_string();
                match dev.events().await {
                    Ok(mut events) => {
                        while let Some(ev) = events.next().await {
                            if let DeviceEvent::PropertyChanged(
                                bluer::DeviceProperty::ManufacturerData(data_map),
                            ) = ev
                                && let Some(data) = data_map.get(&RUUVI_MANUFACTURER_ID)
                                && let Some(format) = data.first()
                            {
                                if format == &0x05 {
                                    let data = RuuviSensorData::now(address.clone(), data);
                                    println!("{data}");
                                } else {
                                    println!("{address}: unsupported format {format}");
                                }
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("Error getting device events: {e:#?}");
                    }
                }
            });
        }
    }
    Ok(())
}

fn now() -> ZonedDateTime {
    let now = ZonedDateTime::now();
    now.round(Unit::Second).unwrap_or(now)
}

struct RuuviSensorData {
    timestamp: Timestamp,
    device: String,
    temperature: f32,
    humidity: f32,
    pressure: f32,
}

impl RuuviSensorData {
    fn now(device: String, data: &[u8]) -> Self {
        let timestamp = Timestamp::now();
        let temperature = f32::from(parse_u16(data, 1)) * 0.005;
        let humidity = f32::from(parse_u16(data, 3)) * 0.0025;
        let pressure = (f32::from(parse_u16(data, 5)) + 50_000.0) / 100.0;
        Self {
            timestamp,
            device,
            temperature,
            humidity,
            pressure,
        }
    }
}

impl fmt::Display for RuuviSensorData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let timestamp = self.timestamp.to_zoned_datetime(TimeZone::system());
        let timestamp = timestamp.round(Unit::Second).unwrap_or(timestamp);
        write!(
            f,
            "{}: {}: {:.2} °C, {:.2} %, {:.2} hPa",
            timestamp, self.device, self.temperature, self.humidity, self.pressure
        )
    }
}

fn parse_u16(data: &[u8], start: usize) -> u16 {
    data.get(start..(start.wrapping_add(2)))
        .and_then(|s| s.as_array::<2>())
        .map_or_default(|a| u16::from_be_bytes(*a))
}
