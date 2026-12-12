/**
 * Where the sun is, from the published solar equations (the sun's declination and the equation of time from the
 * day of the year, the hour angle at elevation −0.833°). Pure: no network, no geolocation, no clock (plan §12.4).
 */

export interface Place {
  latitude: number;
  longitude: number;
}

export interface SunDay {
  rise: Date | null;
  set: Date | null;
  /** The sun stays above (`day`) or under (`night`) the horizon all that day; `rise` and `set` are then null. */
  polar: 'day' | 'night' | null;
}

const RAD = Math.PI / 180;
/** The zenith angle of the horizon's crossing: the sun's radius and the refraction included. */
const HORIZON = 90.833;
const DAY_MS = 86_400_000;

/** The crossings of elevation −0.833° on the UTC day of `day`. */
export function sunDay(day: Date, place: Place): SunDay {
  const start = Date.UTC(day.getUTCFullYear(), day.getUTCMonth(), day.getUTCDate());
  const dayOfYear = Math.round((start - Date.UTC(day.getUTCFullYear(), 0, 1)) / DAY_MS) + 1;
  const g = ((2 * Math.PI) / 365) * (dayOfYear - 1);
  const equationOfTime =
    229.18 *
    (0.000075 +
      0.001868 * Math.cos(g) -
      0.032077 * Math.sin(g) -
      0.014615 * Math.cos(2 * g) -
      0.040849 * Math.sin(2 * g));
  const declination =
    0.006918 -
    0.399912 * Math.cos(g) +
    0.070257 * Math.sin(g) -
    0.006758 * Math.cos(2 * g) +
    0.000907 * Math.sin(2 * g) -
    0.002697 * Math.cos(3 * g) +
    0.00148 * Math.sin(3 * g);
  const phi = place.latitude * RAD;
  const cosHour =
    Math.cos(HORIZON * RAD) / (Math.cos(phi) * Math.cos(declination)) - Math.tan(phi) * Math.tan(declination);
  if (cosHour > 1) return { rise: null, set: null, polar: 'night' };
  if (cosHour < -1) return { rise: null, set: null, polar: 'day' };
  const hour = Math.acos(cosHour) / RAD;
  const at = (minutes: number) => new Date(start + minutes * 60_000);
  return {
    rise: at(720 - 4 * (place.longitude + hour) - equationOfTime),
    set: at(720 - 4 * (place.longitude - hour) - equationOfTime),
    polar: null,
  };
}

/** `"<latitude>,<longitude>"` in degrees, north and east positive; null for nothing or for a value out of range. */
export function parsePlace(setting: string | null): Place | null {
  if (setting === null) return null;
  const parts = setting.split(',');
  if (parts.length !== 2 || parts.some((part) => !/^\s*[+-]?\d+(\.\d+)?\s*$/.test(part))) return null;
  const [latitude, longitude] = parts.map(Number);
  if (Math.abs(latitude) > 90 || Math.abs(longitude) > 180) return null;
  return { latitude, longitude };
}
