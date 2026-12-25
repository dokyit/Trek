## Clock times and dates, as they go into another message

# $hour is 0 to 23, $minute two digits.
time-clock = { $hour ->
    [0] 12
    [13] 1
    [14] 2
    [15] 3
    [16] 4
    [17] 5
    [18] 6
    [19] 7
    [20] 8
    [21] 9
    [22] 10
    [23] 11
   *[other] { $hour }
}:{ $minute } { $hour ->
    [0] AM
    [1] AM
    [2] AM
    [3] AM
    [4] AM
    [5] AM
    [6] AM
    [7] AM
    [8] AM
    [9] AM
    [10] AM
    [11] AM
   *[other] PM
}
# $time is `time-clock`, $month `time-month`.
time-tomorrow = tomorrow { $time }
time-date = { $month } { $day }, { $time }
time-day = { $month } { $day }, { $year }
# $month is 1 to 12.
time-month = { $month ->
    [1] Jan
    [2] Feb
    [3] Mar
    [4] Apr
    [5] May
    [6] Jun
    [7] Jul
    [8] Aug
    [9] Sep
    [10] Oct
    [11] Nov
   *[12] Dec
}

## How long ago something was

time-now = now
time-minutes = { $count }m
time-hours = { $count }h
time-days = { $count }d
time-yesterday = Yesterday
time-just-now = Just now
# $time is `time-minutes`, `time-hours` or `time-days`.
time-ago = { $time } ago
# In the middle of a sentence, as `time-ago` is.
time-when-now = just now
time-when-on = on { $date }
# $month is `time-month`.
time-short-date = { $month } { $day }

## How long is left

time-left-under-a-minute = under a minute
time-left-hours = { $hours }h { $minutes }m
time-left-days = { $days }d { $hours }h

## How long until something

time-under-a-minute = in under a minute
time-in-minutes = in { $minutes }m
time-in-hours = in { $hours }h { $minutes }m
# $weekday is `time-weekday`, $time `time-clock`.
time-in-days = { $weekday } { $time } (in { $days }d)
# $weekday is 1 (Monday) to 7.
time-weekday = { $weekday ->
    [1] Mon
    [2] Tue
    [3] Wed
    [4] Thu
    [5] Fri
    [6] Sat
   *[7] Sun
}
