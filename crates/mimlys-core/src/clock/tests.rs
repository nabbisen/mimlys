use super::*;

/// LIM-U4: instants render as RFC 3339 UTC with exactly three fractional digits.
#[test]
fn lim_u4_instant_renders_rfc3339_utc_milliseconds() {
    let i = Instant::from_unix_millis(1_767_225_600_123).unwrap();
    assert_eq!(i.to_rfc3339(), "2026-01-01T00:00:00.123Z");
    let zero = Instant::from_unix_millis(0).unwrap();
    assert_eq!(zero.to_rfc3339(), "1970-01-01T00:00:00.000Z");
}

/// LIM-U4: parsing accepts offsets and extra precision and normalizes to UTC milliseconds.
#[test]
fn lim_u4_instant_parses_offsets_and_truncates_sub_millisecond() {
    let a = Instant::parse("2026-01-01T09:00:00.123456+09:00").unwrap();
    assert_eq!(a.to_rfc3339(), "2026-01-01T00:00:00.123Z");
    let b = Instant::parse("2026-01-01T00:00:00Z").unwrap();
    assert_eq!(b.unix_millis(), 1_767_225_600_000);
    assert_eq!(
        Instant::parse("yesterday"),
        Err(InstantError::Parse("yesterday".into()))
    );
}

/// LIM-U4: serde round trip uses the RFC 3339 string.
#[test]
fn lim_u4_instant_serde_round_trip() {
    let i = Instant::from_unix_millis(1_767_225_600_123).unwrap();
    let json = serde_json::to_string(&i).unwrap();
    assert_eq!(json, "\"2026-01-01T00:00:00.123Z\"");
    let back: Instant = serde_json::from_str(&json).unwrap();
    assert_eq!(back, i);
}

/// LIM-U3: arithmetic in milliseconds, with range errors instead of wrapping.
#[test]
fn lim_u3_instant_arithmetic() {
    let i = Instant::from_unix_millis(1_000).unwrap();
    assert_eq!(i.plus_millis(500).unwrap().unix_millis(), 1_500);
    assert_eq!(i.millis_until(i.plus_millis(-250).unwrap()), -250);
    assert!(matches!(
        i.plus_millis(i64::MAX),
        Err(InstantError::OutOfRange(_))
    ));
}

/// REQ-ARCH-006: the fake clock moves only when told to; the system clock is monotone enough to order.
#[test]
fn req_arch_006_fake_clock_is_controllable() {
    let clock = FakeClock::default();
    let t0 = clock.now();
    assert_eq!(clock.now(), t0);
    clock.advance_millis(30);
    assert_eq!(t0.millis_until(clock.now()), 30);
    let later = t0.plus_millis(10_000).unwrap();
    clock.set(later);
    assert_eq!(clock.now(), later);
    let s1 = SystemClock.now();
    let s2 = SystemClock.now();
    assert!(s2 >= s1);
}

/// LIM-U4: the range of an instant is mimlys's own (020a-2): both bounds are accepted, each one
/// millisecond beyond is refused, whatever the time library accepts; the bounds print and parse
/// as they did in 0.16.0, and the 999 ms above the last whole second are refused whole.
#[test]
fn lim_u4_the_range_of_an_instant_is_held_by_mimlys() {
    for edge in [INSTANT_MIN_MILLIS, INSTANT_MAX_MILLIS] {
        assert_eq!(Instant::from_unix_millis(edge).unwrap().unix_millis(), edge);
    }
    for beyond in [
        INSTANT_MIN_MILLIS - 1,
        INSTANT_MAX_MILLIS + 1,
        i64::MIN,
        i64::MAX,
    ] {
        assert_eq!(
            Instant::from_unix_millis(beyond),
            Err(InstantError::OutOfRange(beyond)),
            "{beyond}"
        );
    }
    let first = Instant::from_unix_millis(INSTANT_MIN_MILLIS)
        .unwrap()
        .to_rfc3339();
    let last = Instant::from_unix_millis(INSTANT_MAX_MILLIS)
        .unwrap()
        .to_rfc3339();
    assert_eq!(first, "-9999-01-02T01:59:59.000Z");
    assert_eq!(last, "9999-12-30T22:00:00.000Z");
    // The upper bound's text reads back. The lower bound's does not, today: the library prints a
    // negative year as `-9999` and reads only the six-digit form of RFC 3339's extension
    // (`-009999`). That is held as it is (nothing writes an instant that early; the bound is
    // the library's own).
    assert_eq!(Instant::parse(&last).unwrap().to_rfc3339(), last);
    assert_eq!(
        Instant::parse(&first),
        Err(InstantError::Parse(first.clone()))
    );
    assert_eq!(
        Instant::parse("-009999-01-02T01:59:59.000Z")
            .unwrap()
            .unix_millis(),
        INSTANT_MIN_MILLIS
    );
    for text in ["9999-12-30T22:00:00.001Z", "9999-12-30T22:00:00.999Z"] {
        assert!(
            matches!(Instant::parse(text), Err(InstantError::OutOfRange(_))),
            "{text}"
        );
    }
}
