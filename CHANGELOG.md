# calc-engine changelog

## 0.1.5 (2027-01-01)

- Two currencies without an amount give the exchange rate for 1, with five digits: `usd to eur`, `usd eur`, `usd/eur`,
  `$ to €`, `pounds to dollars`. `1 yen to usd` is 0.0066973 USD, not 0.01.
- `rate_pair` tells a program whether a text asks for a rate.

## 0.1.4 (2026-12-28)

- `a quarter of 80` is 20. The "a" was read as amperes; "one third of" works too.

## 0.1.3 (2026-12-27)

- `days until Dec 25 2027` counts the days. Weeks, months and years work too, as does `since`.
- `days between Jan 1 2027 and Dec 25 2027` counts the days, in either order.
- A date written with its weekday is read: `Friday, December 25, 2026`.
- A number too long to write out is rounded before its exponent: `170!` is `7.257415615e306`.
- `Locale::write` puts a locale's separators into a plain number.

## 0.1.2 (2026-12-27)

- A line that is only a percentage counts in the total as that share of the amounts above it: `dinner 80`,
  `tip 18%`, `total` is 94.4. A discount takes away. A line that notes a rate (`tax rate 7%`, `fee = 5%`) does not count.
- `LineResult::is_share` says whether sums count a line that way.
- A time of day plus or minus a length of time is a time: `9:30 + 45 min` is 10:15, `9am + 90 min` is 10:30 am.
- Spaces group thousands: `5 % × 1 000`. `kgs` and `cms` are read.
- A mistyped unit after `to` or `in` is an error in a notepad line, not the amount unconverted.
- Error messages are in plain words: `Unknown word: Rent`, `kg and m can't be added`.

## 0.1.1 (2026-12-27)

- Fixed wrong answers when a term multiplied or divided by a percentage is added to something: `10 + 200/50%`
  is 410, not 10.04.
- Dividing by an amount with a unit: `60 km / 2 hours` is 30 km/hour, not 30 km hours.
- The letter x between two quantities multiplies: `5% x 1000`, `3x4`, `5 ft x 3 ft`.

## 0.1.0 (2026-12-25)

- First version: expressions with units, percentages, currencies and dates, notepad documents, integer math, unit
  conversion, graph sampling and a command line.
