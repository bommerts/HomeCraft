// City presets for the Sun Settings dialog: location, standard time zone and
// whether the city observes daylight saving time (the rule itself follows
// from the location, see dstRuleFor in solar.ts).

export interface City {
  name: string;
  region: string;
  latitude: number;
  longitude: number;
  /** Standard time zone, hours east of UTC. */
  utcOffset: number;
  dst: boolean;
}

const c = (name: string, region: string, latitude: number, longitude: number, utcOffset: number, dst: boolean): City => ({
  name,
  region,
  latitude,
  longitude,
  utcOffset,
  dst,
});

export const CITIES: City[] = [
  // North America
  c('Anchorage, AK', 'North America', 61.22, -149.9, -9, true),
  c('Atlanta, GA', 'North America', 33.75, -84.39, -5, true),
  c('Boston, MA', 'North America', 42.36, -71.06, -5, true),
  c('Calgary, AB', 'North America', 51.05, -114.07, -7, true),
  c('Chicago, IL', 'North America', 41.88, -87.63, -6, true),
  c('Dallas, TX', 'North America', 32.78, -96.8, -6, true),
  c('Denver, CO', 'North America', 39.74, -104.99, -7, true),
  c('Honolulu, HI', 'North America', 21.31, -157.86, -10, false),
  c('Houston, TX', 'North America', 29.76, -95.37, -6, true),
  c('Kansas City, MO', 'North America', 39.1, -94.58, -6, true),
  c('Los Angeles, CA', 'North America', 34.05, -118.24, -8, true),
  c('Mexico City', 'North America', 19.43, -99.13, -6, false),
  c('Miami, FL', 'North America', 25.76, -80.19, -5, true),
  c('Minneapolis, MN', 'North America', 44.98, -93.27, -6, true),
  c('Montreal, QC', 'North America', 45.5, -73.57, -5, true),
  c('Nashville, TN', 'North America', 36.16, -86.78, -6, true),
  c('New York, NY', 'North America', 40.71, -74.01, -5, true),
  c('Phoenix, AZ', 'North America', 33.45, -112.07, -7, false),
  c('Portland, OR', 'North America', 45.52, -122.68, -8, true),
  c('Salt Lake City, UT', 'North America', 40.76, -111.89, -7, true),
  c('San Francisco, CA', 'North America', 37.77, -122.42, -8, true),
  c('Seattle, WA', 'North America', 47.61, -122.33, -8, true),
  c('Toronto, ON', 'North America', 43.65, -79.38, -5, true),
  c('Vancouver, BC', 'North America', 49.28, -123.12, -8, true),
  c('Washington, DC', 'North America', 38.9, -77.04, -5, true),
  // South America
  c('Buenos Aires', 'South America', -34.6, -58.38, -3, false),
  c('Lima', 'South America', -12.05, -77.04, -5, false),
  c('Santiago', 'South America', -33.45, -70.67, -4, true),
  c('São Paulo', 'South America', -23.55, -46.63, -3, false),
  // Europe
  c('Amsterdam', 'Europe', 52.37, 4.9, 1, true),
  c('Athens', 'Europe', 37.98, 23.73, 2, true),
  c('Berlin', 'Europe', 52.52, 13.4, 1, true),
  c('Dublin', 'Europe', 53.35, -6.26, 0, true),
  c('Lisbon', 'Europe', 38.72, -9.14, 0, true),
  c('London', 'Europe', 51.51, -0.13, 0, true),
  c('Madrid', 'Europe', 40.42, -3.7, 1, true),
  c('Moscow', 'Europe', 55.76, 37.62, 3, false),
  c('Paris', 'Europe', 48.86, 2.35, 1, true),
  c('Rome', 'Europe', 41.9, 12.5, 1, true),
  c('Stockholm', 'Europe', 59.33, 18.07, 1, true),
  c('Zürich', 'Europe', 47.38, 8.54, 1, true),
  // Africa and the Middle East
  c('Cairo', 'Africa & Middle East', 30.04, 31.24, 2, false),
  c('Cape Town', 'Africa & Middle East', -33.92, 18.42, 2, false),
  c('Dubai', 'Africa & Middle East', 25.2, 55.27, 4, false),
  c('Johannesburg', 'Africa & Middle East', -26.2, 28.05, 2, false),
  c('Lagos', 'Africa & Middle East', 6.52, 3.38, 1, false),
  c('Nairobi', 'Africa & Middle East', -1.29, 36.82, 3, false),
  // Asia
  c('Bangkok', 'Asia', 13.76, 100.5, 7, false),
  c('Beijing', 'Asia', 39.9, 116.41, 8, false),
  c('Delhi', 'Asia', 28.61, 77.21, 5.5, false),
  c('Hong Kong', 'Asia', 22.32, 114.17, 8, false),
  c('Mumbai', 'Asia', 19.08, 72.88, 5.5, false),
  c('Seoul', 'Asia', 37.57, 126.98, 9, false),
  c('Shanghai', 'Asia', 31.23, 121.47, 8, false),
  c('Singapore', 'Asia', 1.35, 103.82, 8, false),
  c('Tokyo', 'Asia', 35.68, 139.69, 9, false),
  // Oceania
  c('Auckland', 'Oceania', -36.85, 174.76, 12, true),
  c('Brisbane', 'Oceania', -27.47, 153.03, 10, false),
  c('Melbourne', 'Oceania', -37.81, 144.96, 10, true),
  c('Perth', 'Oceania', -31.95, 115.86, 8, false),
  c('Sydney', 'Oceania', -33.87, 151.21, 10, true),
];

export function cityByName(name: string | undefined): City | undefined {
  return name ? CITIES.find((x) => x.name === name) : undefined;
}

/** The preset at (about) this location, if any. */
export function cityAt(latitude: number, longitude: number): City | undefined {
  return CITIES.find((x) => Math.abs(x.latitude - latitude) < 0.02 && Math.abs(x.longitude - longitude) < 0.02);
}
