import { describe, expect, it } from 'vitest';
import {
  addDays,
  clockSunTimes,
  clockToStandard,
  dayOfWeek,
  dstRuleFor,
  formatClock,
  formatUtcOffset,
  isDstInEffect,
  julianDay,
  nthSunday,
  parseDate,
  solarPosition,
  sunDirection,
  sunPositionFor,
  sunTimes,
  type SunSettings,
} from './solar';

const near = (actual: number, expected: number, tol: number): void => {
  expect(Math.abs(actual - expected)).toBeLessThanOrEqual(tol);
};
const hm = (h: number, m: number): number => h * 60 + m;

describe('calendar helpers', () => {
  it('computes Julian days and weekdays', () => {
    expect(julianDay({ y: 2000, m: 1, d: 1 })).toBe(2451544.5);
    expect(dayOfWeek({ y: 2026, m: 10, d: 11 })).toBe(0); // a Sunday
    expect(dayOfWeek({ y: 2026, m: 6, d: 21 })).toBe(0);
    expect(addDays({ y: 2026, m: 12, d: 31 }, 1)).toEqual({ y: 2027, m: 1, d: 1 });
    expect(addDays({ y: 2024, m: 3, d: 1 }, -1)).toEqual({ y: 2024, m: 2, d: 29 });
  });

  it('parses only real dates', () => {
    expect(parseDate('2026-06-21')).toEqual({ y: 2026, m: 6, d: 21 });
    expect(parseDate('2026-02-30')).toBeNull();
    expect(parseDate('nonsense')).toBeNull();
  });

  it('formats clock times and offsets', () => {
    expect(formatClock(hm(14, 5))).toBe('2:05 PM');
    expect(formatClock(0)).toBe('12:00 AM');
    expect(formatClock(hm(12, 0))).toBe('12:00 PM');
    expect(formatClock(hm(9, 30), true)).toBe('09:30');
    expect(formatUtcOffset(-6)).toBe('UTC−6');
    expect(formatUtcOffset(5.5)).toBe('UTC+5:30');
  });
});

describe('NOAA solar position', () => {
  // Reference values from the NOAA Solar Calculator (gml.noaa.gov/grad/solcalc).
  it('June solstice, latitude 40°N, longitude 105°W at local standard noon (MST)', () => {
    const p = solarPosition({ latitude: 40, longitude: -105, date: '2026-06-21', minutes: hm(12, 0), utcOffset: -7 });
    near(p.elevation, 73.4, 0.3);
    near(p.azimuth, 180, 3);
    near(p.declination, 23.44, 0.05);
    near(p.eqOfTime, -1.6, 0.4);
  });

  it('the same instant expressed as 13:00 MDT (daylight saving observed)', () => {
    const sun: SunSettings = { date: '2026-06-21', minutes: hm(13, 0), utcOffset: -7, dst: true, auto: true };
    const loc = { latitude: 40, longitude: -105 };
    expect(clockToStandard(sun, loc, sun.minutes)).toBe(hm(12, 0));
    const p = sunPositionFor(sun, loc);
    near(p.elevation, 73.4, 0.3);
    near(p.azimuth, 180, 3);
  });

  it('December solstice at the same place is low in the southern sky', () => {
    const p = solarPosition({ latitude: 40, longitude: -105, date: '2026-12-21', minutes: hm(12, 0), utcOffset: -7 });
    near(p.elevation, 26.6, 0.3);
    near(p.azimuth, 180, 2);
    near(p.declination, -23.44, 0.05);
  });

  it('morning sun is in the east, afternoon sun in the west', () => {
    const am = solarPosition({ latitude: 40, longitude: -105, date: '2026-03-20', minutes: hm(8, 0), utcOffset: -7 });
    const pm = solarPosition({ latitude: 40, longitude: -105, date: '2026-03-20', minutes: hm(16, 0), utcOffset: -7 });
    expect(am.azimuth).toBeGreaterThan(90);
    expect(am.azimuth).toBeLessThan(135);
    expect(pm.azimuth).toBeGreaterThan(225);
    expect(pm.azimuth).toBeLessThan(270);
    // Solar noon is ~12:07 MST here (longitude and equation of time), so not exactly symmetric.
    near(am.elevation, pm.elevation, 4);
  });

  it('agrees with spherical trigonometry an hour before noon (12:00 MDT = 11:00 MST)', () => {
    // Hour angle ≈ -15.4°, declination 23.44°, latitude 40°:
    // sin(alt) = sin φ sin δ + cos φ cos δ cos H -> 68.9°; cos(az) = (sin δ - sin alt sin φ) / (cos alt cos φ) -> 137°.
    const p = solarPosition({ latitude: 40, longitude: -105, date: '2026-06-21', minutes: hm(11, 0), utcOffset: -7 });
    near(p.elevation, 68.9, 0.4);
    near(p.azimuth, 137, 1.5);
  });

  it('southern hemisphere noon sun is in the north', () => {
    const p = solarPosition({ latitude: -33.87, longitude: 151.21, date: '2026-06-21', minutes: hm(12, 0), utcOffset: 10 });
    expect(p.azimuth > 330 || p.azimuth < 30).toBe(true);
    near(p.elevation, 90 - 33.87 - 23.44, 0.5);
  });
});

describe('sunrise and sunset', () => {
  it('Denver on the June solstice (MDT)', () => {
    const loc = { latitude: 39.74, longitude: -104.99 };
    const t = clockSunTimes({ date: '2026-06-21', utcOffset: -7, dst: true }, loc);
    near(t.sunrise!, hm(5, 32), 3);
    near(t.sunset!, hm(20, 31), 3);
    near(t.noon, hm(13, 1), 2);
    expect(t.polar).toBeNull();
  });

  it('London at the March equinox (GMT)', () => {
    const t = sunTimes(51.5, -0.13, '2026-03-20', 0);
    near(t.sunrise!, hm(6, 3), 4);
    near(t.sunset!, hm(18, 14), 4);
    near(t.dayLength, 12 * 60 + 10, 6);
  });

  it('Sydney on the December solstice (AEDT)', () => {
    const t = clockSunTimes({ date: '2026-12-21', utcOffset: 10, dst: true }, { latitude: -33.87, longitude: 151.21 });
    near(t.sunrise!, hm(5, 41), 4);
    near(t.sunset!, hm(20, 5), 4);
  });

  it('reports polar night and midnight sun', () => {
    expect(sunTimes(69.65, 18.96, '2026-12-21', 1).polar).toBe('night');
    expect(sunTimes(69.65, 18.96, '2026-06-21', 1).polar).toBe('day');
    expect(sunTimes(69.65, 18.96, '2026-06-21', 1).sunrise).toBeNull();
  });

  it('the sun is at the horizon at sunrise', () => {
    const t = sunTimes(40, -105, '2026-06-21', -7);
    const p = solarPosition({ latitude: 40, longitude: -105, date: '2026-06-21', minutes: t.sunrise!, utcOffset: -7 });
    near(p.elevation, -0.833 + 0.57, 0.35);
  });
});

describe('daylight saving time', () => {
  it('finds the transition Sundays', () => {
    expect(nthSunday(2026, 3, 2)).toBe(8);
    expect(nthSunday(2026, 11, 1)).toBe(1);
    expect(nthSunday(2026, 3, -1)).toBe(29);
    expect(nthSunday(2026, 10, -1)).toBe(25);
  });

  it('applies the North American rule', () => {
    expect(dstRuleFor(40, -105)).toBe('na');
    expect(isDstInEffect('2026-03-07', 40, -105)).toBe(false);
    expect(isDstInEffect('2026-03-08', 40, -105)).toBe(true);
    expect(isDstInEffect('2026-07-01', 40, -105)).toBe(true);
    expect(isDstInEffect('2026-10-31', 40, -105)).toBe(true);
    expect(isDstInEffect('2026-11-01', 40, -105)).toBe(false);
  });

  it('applies the European and southern rules', () => {
    expect(dstRuleFor(51.5, -0.1)).toBe('eu');
    expect(isDstInEffect('2026-03-28', 51.5, -0.1)).toBe(false);
    expect(isDstInEffect('2026-03-29', 51.5, -0.1)).toBe(true);
    expect(isDstInEffect('2026-10-25', 51.5, -0.1)).toBe(false);
    expect(dstRuleFor(-33.87, 151.21)).toBe('au');
    expect(isDstInEffect('2026-01-15', -33.87, 151.21)).toBe(true);
    expect(isDstInEffect('2026-07-15', -33.87, 151.21)).toBe(false);
    expect(dstRuleFor(-36.85, 174.76)).toBe('nz');
    expect(dstRuleFor(-33.45, -70.67)).toBe('cl');
  });
});

describe('sun direction in the world', () => {
  it('points south (+Z) at azimuth 180 with north up', () => {
    const d = sunDirection(180, 0, 0);
    near(d.x, 0, 1e-9);
    near(d.y, 0, 1e-9);
    near(d.z, 1, 1e-9);
  });

  it('points east (+X) at azimuth 90 and up at elevation 90', () => {
    const e = sunDirection(90, 0, 0);
    near(e.x, 1, 1e-9);
    const up = sunDirection(123, 90, 0);
    near(up.y, 1, 1e-9);
  });

  it('follows the plan north angle (north rotated 90° clockwise = plan right)', () => {
    // With north pointing to plan right (+X), a sun due north is at +X.
    const d = sunDirection(0, 0, 90);
    near(d.x, 1, 1e-9);
    near(d.z, 0, 1e-9);
    const len = Math.hypot(...Object.values(sunDirection(200, 30, 37)));
    near(len, 1, 1e-9);
  });
});
