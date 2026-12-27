## Clock times and dates, as they go into another message

time-clock = { $hour }:{ $minute }
time-tomorrow = domani alle { $time }
time-date = { $day } { $month } alle { $time }
time-day = { $day } { $month } { $year }
time-month = { $month ->
    [1] gen
    [2] feb
    [3] mar
    [4] apr
    [5] mag
    [6] giu
    [7] lug
    [8] ago
    [9] set
    [10] ott
    [11] nov
   *[12] dic
}

## How long ago something was

# A number and its unit stay on one line: the space between them is a no-break one.
time-now = ora
time-minutes = { $count } min
time-hours = { $count } h
time-days = { $count } g
time-yesterday = Ieri
time-just-now = Adesso
time-ago = { $time } fa
time-when-now = adesso
time-when-on = in data { $date }
time-short-date = { $day } { $month }

## How long is left

time-left-under-a-minute = meno di un minuto
time-left-hours = { $hours } h { $minutes } min
time-left-days = { $days } g { $hours } h

## How long until something

time-under-a-minute = tra meno di un minuto
time-in-minutes = tra { $minutes } min
time-in-hours = tra { $hours } h { $minutes } min
time-in-days = { $weekday } alle { $time } (tra { $days } g)
time-weekday = { $weekday ->
    [1] lun
    [2] mar
    [3] mer
    [4] gio
    [5] ven
    [6] sab
   *[7] dom
}
