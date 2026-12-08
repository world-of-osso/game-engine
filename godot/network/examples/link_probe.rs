//! Sample the same Lightyear RTT estimate as the game client, without entering the world.
use game_engine_network::{BridgeConfig, Event, NetworkBridge};
use std::{
    net::SocketAddr,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

// The server closes unauthenticated connections after 30 seconds.
const MAX_WINDOW_SECS: u32 = 25;
const WARMUP_SECS: u32 = 5;
const TRANSITION_TIMEOUT: Duration = Duration::from_secs(3);
const EVENT_POLL: Duration = Duration::from_millis(10);

fn main() -> Result<(), String> {
    let (address, seconds) = read_args()?;
    let windows = seconds.div_ceil(MAX_WINDOW_SECS);
    let mut remaining = seconds;
    let mut samples = Vec::new();
    for windows_left in (1..=windows).rev() {
        let window = windows - windows_left + 1;
        let window_secs = remaining.div_ceil(windows_left);
        sample_window(address, window, window_secs, &mut samples)?;
        remaining -= window_secs;
    }
    let [median, p95, max] = summarize(&mut samples).ok_or("no RTT samples after warm-up")?;
    println!(
        "summary seconds={seconds} samples={} median_ms={median:.6} p95_ms={p95:.6} max_ms={max:.6}",
        samples.len()
    );
    Ok(())
}

fn read_args() -> Result<(SocketAddr, u32), String> {
    let [address, seconds]: [String; 2] = std::env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "usage: link_probe <IP:PORT> <seconds>")?;
    let address = address
        .parse()
        .map_err(|error| format!("address: {error}"))?;
    let seconds = seconds
        .parse()
        .map_err(|error| format!("seconds: {error}"))?;
    if seconds <= WARMUP_SECS {
        return Err(format!("seconds must exceed {WARMUP_SECS}"));
    }
    Ok((address, seconds))
}

fn sample_window(
    address: SocketAddr,
    window: u32,
    seconds: u32,
    samples: &mut Vec<Duration>,
) -> Result<(), String> {
    let client_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos() as u64;
    let mut bridge = BridgeConfig::new().connect(address, client_id)?;
    wait_for_event(&mut bridge, "connect", |event| {
        matches!(event, Event::Connected)
    })?;
    println!("connected window={window} address={address} seconds={seconds}");
    let start = Instant::now();
    for second in 1..=seconds {
        let deadline = start + Duration::from_secs(u64::from(second));
        thread::sleep(deadline.saturating_duration_since(Instant::now()));
        for event in bridge.drain_events()? {
            check_connection(event)?;
        }
        record_sample(samples, window, second, bridge.round_trip_time());
    }
    bridge.disconnect()?;
    wait_for_event(&mut bridge, "disconnect", |event| {
        matches!(event, Event::Disconnected(_))
    })?;
    bridge.stop()
}

fn wait_for_event(
    bridge: &mut NetworkBridge,
    transition: &str,
    matches: fn(&Event) -> bool,
) -> Result<(), String> {
    let deadline = Instant::now() + TRANSITION_TIMEOUT;
    while Instant::now() < deadline {
        for event in bridge.drain_events()? {
            if matches(&event) {
                return Ok(());
            }
            check_connection(event)?;
        }
        thread::sleep(EVENT_POLL);
    }
    Err(format!("timed out waiting for {transition}"))
}

fn check_connection(event: Event) -> Result<(), String> {
    match event {
        Event::ProtocolRejected(reason) => Err(reason),
        Event::Disconnected(reason) => Err(format!("disconnected: {reason:?}")),
        _ => Ok(()),
    }
}

fn record_sample(samples: &mut Vec<Duration>, window: u32, second: u32, rtt: Option<Duration>) {
    let warmup = second <= WARMUP_SECS;
    let Some(rtt) = rtt else {
        println!("sample window={window} second={second} warmup={warmup} rtt_ms=unavailable");
        return;
    };
    println!(
        "sample window={window} second={second} warmup={warmup} rtt_ms={:.6}",
        millis(rtt)
    );
    if !warmup {
        samples.push(rtt);
    }
}

fn summarize(samples: &mut [Duration]) -> Option<[f64; 3]> {
    if samples.is_empty() {
        return None;
    }
    samples.sort_unstable();
    let nearest_rank = |percent: usize| samples[(samples.len() * percent).div_ceil(100) - 1];
    Some([50, 95, 100].map(|percent| millis(nearest_rank(percent))))
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_each_windows_warmup_and_uses_nearest_rank() {
        let mut samples = Vec::new();
        for window in [1, 2] {
            record_sample(&mut samples, window, 5, Some(Duration::from_millis(900)));
        }
        record_sample(&mut samples, 2, 6, None);
        for ms in (1..=20).rev() {
            record_sample(&mut samples, 2, 7, Some(Duration::from_millis(ms)));
        }
        assert_eq!(samples.len(), 20);
        assert_eq!(summarize(&mut samples), Some([10.0, 19.0, 20.0]));
        assert_eq!(summarize(&mut []), None);
    }
}
