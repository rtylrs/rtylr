use super::*;

fn at(text: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap()
}

fn shift(date: &str, start: &str, end: &str, timezone: &str) -> Finished {
    Finished {
        id: 1,
        business_id: 1,
        status: SCHEDULED.into(),
        date: date.parse().unwrap(),
        start_time: start.into(),
        end_time: end.into(),
        timezone: timezone.into(),
        staff_id: 1,
        employee_id: 1,
    }
}

#[test]
fn shift_times_follow_the_local_clock() {
    let hours = |date, start, end, tz| window(&shift(date, start, end, tz));
    assert_eq!(
        hours("2026-12-01", "22:00", "06:00", "Asia/Beirut"),
        Some((at("2026-12-01 20:00"), at("2026-12-02 04:00")))
    );
    // Paris loses 02:00 to 03:00 on 29 March 2026 and repeats it on 25 October.
    assert_eq!(
        hours("2026-03-28", "22:00", "06:00", "Europe/Paris"),
        Some((at("2026-03-28 21:00"), at("2026-03-29 04:00")))
    );
    assert_eq!(
        hours("2026-03-29", "02:30", "08:00", "Europe/Paris"),
        Some((at("2026-03-29 01:30"), at("2026-03-29 06:00")))
    );
    assert_eq!(
        hours("2026-10-24", "22:00", "06:00", "Europe/Paris"),
        Some((at("2026-10-24 20:00"), at("2026-10-25 05:00")))
    );
    // An hour that comes twice: start the first time round, end the second. Beirut repeats 23:00 to
    // midnight on 24 October.
    assert_eq!(
        hours("2026-10-24", "17:00", "23:30", "Asia/Beirut"),
        Some((at("2026-10-24 14:00"), at("2026-10-24 21:30")))
    );
    assert_eq!(
        hours("2026-10-25", "02:00", "08:00", "Europe/Paris"),
        Some((at("2026-10-25 00:00"), at("2026-10-25 07:00")))
    );
    assert_eq!(hours("2026-12-01", "09:00", "17:00", "Mars/Base"), None);
    assert_eq!(hours("2026-12-01", "09:00", "17:00", ""), None);
    assert_eq!(hours("2026-12-01", "09:00", "09:00", "UTC"), None);
    assert_eq!(hours("2026-12-01", "16:00:00", "24:00:00", "UTC"), None);
}

#[test]
fn a_shift_is_judged_by_the_time_on_the_clock() {
    let (start, end) = (at("2026-12-10 09:00"), at("2026-12-10 17:00"));
    let last_week = (at("2026-12-03 09:00"), Some(at("2026-12-03 17:00")));
    let punch = |from, to: Option<&str>| [last_week, (at(from), to.map(at))];
    let worked = |punches: &[Punch]| judge(start, end, punches);
    assert_eq!(
        worked(&punch("2026-12-10 09:20", Some("2026-12-10 17:00"))),
        COMPLETED
    );
    // Two shifts back to back on one clock-in.
    assert_eq!(
        worked(&punch("2026-12-10 01:00", Some("2026-12-10 17:00"))),
        COMPLETED
    );
    // Still clocked in from this shift.
    assert_eq!(worked(&punch("2026-12-10 08:55", None)), COMPLETED);
    // The shift before only, and the shift after only.
    assert_eq!(
        worked(&punch("2026-12-10 01:00", Some("2026-12-10 09:00"))),
        NO_SHOW
    );
    assert_eq!(worked(&punch("2026-12-10 17:00", None)), NO_SHOW);
    assert_eq!(worked(&[last_week]), NO_SHOW);
    // Forgot to clock out two days earlier, so could not clock in again.
    assert_eq!(worked(&punch("2026-12-08 09:00", None)), SCHEDULED);
    // Forgot to clock out the evening before, then clocked out the next evening or never.
    assert_eq!(worked(&punch("2026-12-09 17:55", None)), SCHEDULED);
    assert_eq!(
        worked(&punch("2026-12-09 17:55", Some("2026-12-10 22:00"))),
        SCHEDULED
    );
    // Clocking out the day after does not turn the missed shift into a worked one.
    assert_eq!(
        worked(&punch("2026-12-08 09:00", Some("2026-12-11 09:00"))),
        SCHEDULED
    );
    // Never clocks in, or stopped doing so over a month ago.
    assert_eq!(worked(&[]), SCHEDULED);
    assert_eq!(
        worked(&[(at("2026-11-01 09:00"), Some(at("2026-11-01 17:00")))]),
        SCHEDULED
    );
}

const CLEAR: &str = "DELETE FROM hr_shift_assignments WHERE business_id IN (8901,8902);
    DELETE FROM hr_attendance_records WHERE business_id IN (8901,8902);
    DELETE FROM hr_leave_requests WHERE business_id IN (8901,8902);
    DELETE FROM hr_time_off_requests WHERE business_id IN (8901,8902);
    DELETE FROM hr_shifts WHERE business_id IN (8901,8902);
    DELETE FROM hr_staff WHERE business_id IN (8901,8902);
    DELETE FROM hr_employees WHERE business_id IN (8901,8902);
    DELETE FROM businesses WHERE id IN (8901,8902);
    DELETE FROM users WHERE id=8901";

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn the_job_judges_each_business_by_its_own_clock_ins() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    sqlx::raw_sql(CLEAR).execute(&pool).await?;
    // Staff and employee ids cross over: staff 890101 is employee 890102 and the other way round.
    // Business 8902 has an employee 890201 whose staff id is 890101's neighbour, on New York time.
    // The highest employee and staff ids go first, so tests running alongside cannot be given a lower one.
    sqlx::raw_sql("INSERT INTO users(id,email,password_hash) VALUES(8901,'outcomes@example.test','');
        INSERT INTO businesses(id,owner_id,name,slug,timezone) VALUES
            (8901,8901,'Outcomes 8901','outcomes-a','Asia/Beirut'),(8902,8901,'Outcomes 8902','outcomes-b','America/New_York');
        INSERT INTO hr_employees(id,owner_id,business_id,user_id,first_name,last_name,email) VALUES
            (890201,8902,8902,89021,'Omar','D','omar@example.test'),(890103,8901,8901,89013,'Lea','C','lea@example.test'),
            (890102,8901,8901,89011,'Rana','B','rana@example.test'),(890101,8901,8901,89012,'Sami','A','sami@example.test');
        INSERT INTO hr_staff(id,owner_id,business_id,user_id,employee_id,first_name,last_name,email,role,start_date) VALUES
            (890201,8902,8902,89021,890201,'Omar','D','omar@example.test','staff','2026-01-01'),
            (890103,8901,8901,89013,890103,'Lea','C','lea@example.test','staff','2026-01-01'),
            (890102,8901,8901,89012,NULL,'Sami','A','sami@example.test','staff','2026-01-01'),
            (890101,8901,8901,89011,890102,'Rana','B','rana@example.test','staff','2026-01-01');
        INSERT INTO hr_shifts(id,owner_id,business_id,name,start_time,end_time) VALUES
            (890101,8901,8901,'Morning','09:00','17:00'),(890102,8901,8901,'Broken','16:00','24:00:00'),(890201,8902,8902,'Morning','09:00','17:00');
        INSERT INTO hr_shift_assignments(id,owner_id,business_id,employee_id,shift_id,date,published,status,outcome_source) VALUES
            (890101,8901,8901,890101,890101,'2026-12-10',1,'scheduled',NULL),
            (890102,8901,8901,890102,890101,'2026-12-10',1,'scheduled',NULL),
            (890103,8901,8901,890103,890101,'2026-12-10',1,'scheduled',NULL),
            (890104,8901,8901,890102,890101,'2026-12-09',1,'scheduled',NULL),
            (890105,8901,8901,890102,890101,'2026-12-08',1,'scheduled',NULL),
            (890106,8901,8901,890102,890101,'2026-12-07',1,'completed','manager'),
            (890107,8901,8901,890102,890101,'2026-12-06',0,'scheduled',NULL),
            (890108,8901,8901,890102,890101,'2026-11-20',1,'scheduled',NULL),
            (890109,8901,8901,890102,890101,'2026-12-11',1,'scheduled',NULL),
            (890110,8901,8901,890103,890102,'2026-12-09',1,'scheduled',NULL),
            (890201,8902,8902,890201,890201,'2026-12-10',1,'scheduled',NULL);
        INSERT INTO hr_leave_requests(owner_id,business_id,employee_id,leave_type_id,start_date,end_date,total_days,status) VALUES
            (8901,8901,890101,1,'2026-12-09','2026-12-09',1,'approved');
        INSERT INTO hr_time_off_requests(owner_id,business_id,staff_id,type,start_date,end_date,days_count,status) VALUES
            (8901,8901,890102,'vacation','2026-12-08','2026-12-08',1,'approved');
        INSERT INTO hr_attendance_records(owner_id,business_id,employee_id,date,clock_in_at,clock_out_at) VALUES
            (8901,8901,890101,'2026-12-01','2026-12-01 07:00','2026-12-01 15:00'),
            (8901,8901,890102,'2026-12-10','2026-12-10 07:05','2026-12-10 15:00'),
            (8902,8902,890201,'2026-12-10','2026-12-10 21:30','2026-12-10 23:00')")
        .execute(&pool).await?;
    let now = |text| at(text).and_utc();
    let statuses = || async {
        sqlx::query_as::<_, (i64, String, Option<String>)>(
            "SELECT id-890000,status,outcome_source FROM hr_shift_assignments
            WHERE business_id IN (8901,8902) AND (status<>'scheduled' OR outcome_source IS NOT NULL) ORDER BY id",
        )
        .fetch_all(&pool)
        .await
    };
    let row = |id: i64, status: &str, source: &str| (id, status.to_string(), Some(source.into()));

    // Beirut's shift ended at 15:00 UTC, New York's ends at 22:00.
    run(&pool, now("2026-12-10 15:30")).await?;
    assert_eq!(statuses().await?, [row(106, "completed", "manager")]);
    run(&pool, now("2026-12-10 16:30")).await?;
    let mut expected = vec![
        row(101, "completed", "auto"),
        row(102, "no_show", "auto"),
        row(106, "completed", "manager"),
    ];
    // Lea never clocks in, leave covers the 8th and 9th, and the draft and old shifts stay.
    assert_eq!(statuses().await?, expected);
    assert_eq!(run(&pool, now("2026-12-10 16:45")).await?, 0);

    // 17:30 in New York is after the shift, so 21:30 UTC overlaps its last half hour.
    run(&pool, now("2026-12-10 23:30")).await?;
    expected.push(row(201, "completed", "auto"));
    assert_eq!(statuses().await?, expected);

    // A clock-in added later corrects the automatic no-show.
    sqlx::query("INSERT INTO hr_attendance_records(owner_id,business_id,employee_id,date,clock_in_at,clock_out_at)
        VALUES(8901,8901,890101,'2026-12-10','2026-12-10 08:00','2026-12-10 15:00')")
        .execute(&pool).await?;
    run(&pool, now("2026-12-11 06:00")).await?;
    expected[1] = row(102, "completed", "auto");
    assert_eq!(statuses().await?, expected);
    sqlx::raw_sql(CLEAR).execute(&pool).await?;
    Ok(())
}
