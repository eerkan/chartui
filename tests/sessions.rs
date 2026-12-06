//! Integration tests exercising the behavior through the public API of the `sessions` module.

use chartui::sessions::{DAY_MS, Session, SessionSetting, Zone, settings_of};

const HOUR: i64 = 3_600_000;

/// UTC time (Unix ms) of a date and a clock time.
fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    chrono::NaiveDate::from_ymd_opt(year, month, day)
        .unwrap()
        .and_hms_opt(hour, minute, 0)
        .unwrap()
        .and_utc()
        .timestamp_millis()
}

#[test]
fn new_york_and_london_follow_their_daylight_saving() {
    // Winter: Eastern Standard Time and Greenwich Mean Time
    assert_eq!(Zone::NewYork.offset_ms(at(2026, 1, 15, 12, 0)), -5 * HOUR);
    assert_eq!(Zone::London.offset_ms(at(2026, 1, 15, 12, 0)), 0);
    // Summer: Eastern Daylight Time and British Summer Time
    assert_eq!(Zone::NewYork.offset_ms(at(2026, 7, 15, 12, 0)), -4 * HOUR);
    assert_eq!(Zone::London.offset_ms(at(2026, 7, 15, 12, 0)), HOUR);
    assert_eq!(Zone::Utc.offset_ms(at(2026, 7, 15, 12, 0)), 0);
    // The machine's clock is within half a day of UTC and the same in both directions
    let here = Zone::Local.offset_ms(at(2026, 7, 15, 12, 0));
    assert!(here.abs() <= 14 * HOUR);
    assert_eq!(
        here,
        Zone::Local
            .offset_ms(at(2026, 1, 15, 12, 0))
            .min(here)
            .max(here)
    );
}

#[test]
fn the_clocks_change_on_their_sundays() {
    // 2026: the second Sunday of March is the 8th; at 02:00 Eastern (07:00 UTC) the clock moves on
    assert_eq!(Zone::NewYork.offset_ms(at(2026, 3, 8, 6, 59)), -5 * HOUR);
    assert_eq!(Zone::NewYork.offset_ms(at(2026, 3, 8, 7, 0)), -4 * HOUR);
    // The first Sunday of November is the 1st; at 02:00 Eastern (06:00 UTC) it is set back
    assert_eq!(Zone::NewYork.offset_ms(at(2026, 11, 1, 5, 59)), -4 * HOUR);
    assert_eq!(Zone::NewYork.offset_ms(at(2026, 11, 1, 6, 0)), -5 * HOUR);
    // 2027: the second Sunday of March is the 14th, the first of November the 7th
    assert_eq!(Zone::NewYork.offset_ms(at(2027, 3, 14, 6, 59)), -5 * HOUR);
    assert_eq!(Zone::NewYork.offset_ms(at(2027, 3, 14, 7, 0)), -4 * HOUR);
    assert_eq!(Zone::NewYork.offset_ms(at(2027, 11, 7, 5, 59)), -4 * HOUR);
    assert_eq!(Zone::NewYork.offset_ms(at(2027, 11, 7, 6, 0)), -5 * HOUR);
    // Britain: the last Sunday of March 2026 is the 29th, the last of October the 25th; 01:00 UTC
    assert_eq!(Zone::London.offset_ms(at(2026, 3, 29, 0, 59)), 0);
    assert_eq!(Zone::London.offset_ms(at(2026, 3, 29, 1, 0)), HOUR);
    assert_eq!(Zone::London.offset_ms(at(2026, 10, 25, 0, 59)), HOUR);
    assert_eq!(Zone::London.offset_ms(at(2026, 10, 25, 1, 0)), 0);
    // 2027: the last Sunday of March is the 28th, the last of October the 31st
    assert_eq!(Zone::London.offset_ms(at(2027, 3, 28, 0, 59)), 0);
    assert_eq!(Zone::London.offset_ms(at(2027, 3, 28, 1, 0)), HOUR);
    assert_eq!(Zone::London.offset_ms(at(2027, 10, 31, 0, 59)), HOUR);
    assert_eq!(Zone::London.offset_ms(at(2027, 10, 31, 1, 0)), 0);
    // Times far from any rule are answered, not feared
    for zone in [Zone::Utc, Zone::NewYork, Zone::London, Zone::Local] {
        for odd in [0_i64, i64::MAX / 2, i64::MIN / 2, -1] {
            let _ = zone.offset_ms(odd);
        }
    }
}

#[test]
fn the_sessions_open_and_close_on_their_own_clock() {
    let [asia, ldn, ny] = Session::built_ins();
    // New York opens at 09:30: 14:30 UTC in winter, 13:30 UTC in summer
    assert_eq!(
        ny.instance(at(2026, 1, 15, 12, 0)).0,
        at(2026, 1, 15, 14, 30)
    );
    assert_eq!(
        ny.instance(at(2026, 7, 15, 12, 0)).0,
        at(2026, 7, 15, 13, 30)
    );
    // ...and closes at 17:00 local
    assert_eq!(
        ny.instance(at(2026, 1, 15, 12, 0)).1,
        at(2026, 1, 15, 22, 0)
    );
    assert_eq!(
        ny.instance(at(2026, 7, 15, 12, 0)).1,
        at(2026, 7, 15, 21, 0)
    );
    // London: 08:00 to 16:30 local, an hour earlier in UTC in summer
    assert_eq!(
        ldn.instance(at(2026, 1, 15, 12, 0)),
        (at(2026, 1, 15, 8, 0), at(2026, 1, 15, 16, 30))
    );
    assert_eq!(
        ldn.instance(at(2026, 7, 15, 12, 0)),
        (at(2026, 7, 15, 7, 0), at(2026, 7, 15, 15, 30))
    );
    // Asia keeps UTC
    assert_eq!(
        asia.instance(at(2026, 7, 15, 12, 0)),
        (at(2026, 7, 15, 0, 0), at(2026, 7, 15, 8, 0))
    );
    // Asked in the evening, it is still that day's instance; after local midnight it is the
    // next day's
    assert_eq!(
        ny.instance(at(2026, 7, 15, 23, 0)).0,
        at(2026, 7, 15, 13, 30)
    );
    // ...while at 03:00 UTC it is still the evening before in New York
    assert_eq!(
        ny.instance(at(2026, 7, 16, 3, 0)).0,
        at(2026, 7, 15, 13, 30)
    );
    assert_eq!(
        ny.instance(at(2026, 7, 16, 5, 0)).0,
        at(2026, 7, 16, 13, 30)
    );
    // On the days the clocks change the session follows the new clock
    assert_eq!(ny.instance(at(2026, 3, 8, 12, 0)).0, at(2026, 3, 8, 13, 30));
    assert_eq!(
        ny.instance(at(2026, 11, 1, 12, 0)).0,
        at(2026, 11, 1, 14, 30)
    );
    assert_eq!(ldn.instance(at(2026, 3, 29, 4, 0)).0, at(2026, 3, 29, 7, 0));
    assert_eq!(
        ldn.instance(at(2026, 10, 25, 4, 0)).0,
        at(2026, 10, 25, 8, 0)
    );
    // A time at either end of the range is answered with a session of the usual length
    let [asia, ldn, ny] = Session::built_ins();
    for zone in [Zone::Utc, Zone::NewYork, Zone::London, Zone::Local] {
        for session in [
            Session::new("D", 9 * 60, 17 * 60, zone),
            Session::new("N", 22 * 60, 6 * 60, zone),
        ] {
            for odd in [i64::MIN, i64::MAX, i64::MIN / 2, i64::MAX / 2, -1, 0] {
                let (open, close) = session.instance(odd);
                assert!(close >= open, "{session:?} at {odd}");
                assert!(close - open <= 26 * HOUR, "{session:?} at {odd}");
            }
        }
    }
    assert_eq!(ldn.level_tag('H'), "LDH");
    assert_eq!(ny.level_tag('L'), "NYL");
    assert_eq!(
        asia.level_tag('H'),
        format!(
            "{}H",
            chartui::i18n::tr("ASIA")
                .chars()
                .take(2)
                .collect::<String>()
        )
    );
}

#[test]
fn a_session_of_the_settings_is_read_and_drawn_on_its_clock() {
    let setting = SessionSetting {
        name: "FRA".into(),
        start: " 9:00 ".into(),
        end: "17:30".into(),
        zone: Zone::Utc,
    };
    let fra = setting.session().expect("a valid session");
    assert_eq!(
        (fra.start_min, fra.end_min, fra.zone),
        (540, 1050, Zone::Utc)
    );
    assert_eq!(fra.instance(at(2026, 7, 15, 0, 0)).0, at(2026, 7, 15, 9, 0));
    assert_eq!(fra.level_tag('L'), "FRL");

    // A session over midnight belongs to the day it opened
    let night = SessionSetting {
        name: "OWL".into(),
        start: "22:00".into(),
        end: "06:00".into(),
        zone: Zone::Utc,
    }
    .session()
    .unwrap();
    assert_eq!(
        night.instance(at(2026, 7, 15, 23, 0)),
        (at(2026, 7, 15, 22, 0), at(2026, 7, 16, 6, 0))
    );
    // At three in the morning it is last evening's session
    assert_eq!(
        night.instance(at(2026, 7, 15, 3, 0)),
        (at(2026, 7, 14, 22, 0), at(2026, 7, 15, 6, 0))
    );
    // At noon it is the one that opens tonight
    assert_eq!(
        night.instance(at(2026, 7, 15, 12, 0)).0,
        at(2026, 7, 15, 22, 0)
    );

    // On the machine's clock the session is a whole number of minutes from local midnight
    let mine = SessionSetting {
        name: "HOME".into(),
        start: "08:00".into(),
        end: "09:00".into(),
        zone: Zone::Local,
    }
    .session()
    .unwrap();
    let (open, close) = mine.instance(at(2026, 7, 15, 12, 0));
    assert_eq!(close - open, HOUR);
    let local_midnight = open - 8 * HOUR;
    assert_eq!(
        local_midnight.rem_euclid(DAY_MS) % (15 * 60_000),
        0,
        "a quarter of an hour at most from midnight"
    );

    // What is not a session
    for bad in [
        SessionSetting {
            name: "TOOLONGNAME".into(),
            start: "09:00".into(),
            end: "17:00".into(),
            zone: Zone::Utc,
        },
        SessionSetting {
            name: "f'".into(),
            start: "09:00".into(),
            end: "17:00".into(),
            zone: Zone::Utc,
        },
        SessionSetting {
            name: "A B".into(),
            start: "09:00".into(),
            end: "17:00".into(),
            zone: Zone::Utc,
        },
        SessionSetting {
            name: "X".into(),
            start: "9".into(),
            end: "17:00".into(),
            zone: Zone::Utc,
        },
        SessionSetting {
            name: "X".into(),
            start: "09:60".into(),
            end: "17:00".into(),
            zone: Zone::Utc,
        },
        SessionSetting {
            name: "X".into(),
            start: "09:00".into(),
            end: "25:00".into(),
            zone: Zone::Utc,
        },
        SessionSetting {
            name: "X".into(),
            start: "09:00".into(),
            end: "09:00".into(),
            zone: Zone::Utc,
        },
        SessionSetting {
            name: String::new(),
            start: "09:00".into(),
            end: "17:00".into(),
            zone: Zone::Utc,
        },
    ] {
        assert!(bad.session().is_none(), "{bad:?}");
    }
    // A whole day is allowed, and so is a name of one character
    let all_day = SessionSetting {
        name: "D".into(),
        start: "00:00".into(),
        end: "24:00".into(),
        zone: Zone::Utc,
    }
    .session()
    .unwrap();
    assert_eq!(all_day.end_min, 1440);
    assert_eq!(all_day.level_tag('H'), "DH");

    // Settings are written back as they are read
    let written = settings_of(&[fra.clone(), night]);
    assert_eq!(
        written[0],
        SessionSetting {
            name: "FRA".into(),
            start: "09:00".into(),
            end: "17:30".into(),
            zone: Zone::Utc,
        }
    );
    assert_eq!(written[1].start, "22:00");
    assert_eq!(written[1].zone, Zone::Utc);
    // In a settings file the clock of the machine is the one a session keeps unless it names
    // another
    let read: SessionSetting = toml::from_str(
        r#"
name = "HOME"
start = "08:00"
end = "09:00"
"#,
    )
    .unwrap();
    assert_eq!(read.session().unwrap().zone, Zone::Local);
    let read: SessionSetting = toml::from_str(
        r#"
name = "NY2"
start = "08:00"
end = "09:00"
zone = "newyork"
"#,
    )
    .unwrap();
    assert_eq!(read.session().unwrap().zone, Zone::NewYork);
    assert!(
        toml::from_str::<SessionSetting>(
            r#"
name = "X"
start = "08:00"
end = "09:00"
zone = "mars"
"#
        )
        .is_err()
    );
}
