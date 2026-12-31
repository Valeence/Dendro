// The curves, as `curves.rs` understands them: it checks everything again.

export type Kind = 'fan' | 'radiator' | 'pump';
export type Source = 'cpu' | 'gpu';
/** The speed, in percent, at each of `DEGREES`. */
export type Points = [number, number, number, number, number];
export interface Curve {
  index: number;
  kind: Kind;
  source: Source;
  points: Points;
}

export const DEGREES = [35, 50, 65, 75, 85] as const;
/** The output of the motherboard that is kept for a pump. */
export const PUMP_OUTPUT = 6;

const FLOORS: Record<Kind, number> = { fan: 40, radiator: 50, pump: 80 };
export const floorOf = ({ index, kind }: Curve) => (index === PUMP_OUTPUT ? FLOORS.pump : FLOORS[kind]);

export type Profile = 'quiet' | 'even' | 'cool';
const PROFILES: Record<Profile, Points> = {
  quiet: [40, 45, 55, 75, 100],
  even: [40, 50, 65, 82, 100],
  cool: [55, 65, 80, 90, 100],
};
export const profileNames = Object.keys(PROFILES) as Profile[];

/** A ready-made curve, scaled to what this fan is allowed to do. */
export const profile = (name: Profile, curve: Curve): Points => {
  const floor = floorOf(curve);
  return PROFILES[name].map((point) => Math.round(floor + ((100 - floor) * (point - 40)) / 60)) as Points;
};
const same = (a: Points, b: Points) => a.every((point, index) => point === b[index]);
export const profileOf = (curve: Curve) => profileNames.find((name) => same(profile(name, curve), curve.points));

/** Moves one point. The others give way, so that the curve never goes down. */
export const move = (curve: Curve, index: number, value: number): Curve => {
  const speed = Math.round(Math.min(100, Math.max(floorOf(curve), value)));
  const points = curve.points.map((point, other) =>
    other < index ? Math.min(point, speed) : other > index ? Math.max(point, speed) : speed,
  ) as Points;
  return { ...curve, points };
};

/** The same curve for something else, which may not be allowed to turn as slowly. */
export const withKind = (curve: Curve, kind: Kind): Curve => {
  const next: Curve = { ...curve, kind, source: kind === 'fan' ? curve.source : 'cpu' };
  const known = profileOf(curve);
  const floor = floorOf(next);
  const points = known ? profile(known, next) : (curve.points.map((point) => Math.max(point, floor)) as Points);
  return { ...next, points };
};

export const speedAt = (points: Points, temperature: number) => {
  const next = DEGREES.findIndex((degrees) => temperature < degrees);
  if (next === 0) return points[0];
  if (next < 0) return points[4];
  const share = (temperature - DEGREES[next - 1]) / (DEGREES[next] - DEGREES[next - 1]);
  return points[next - 1] + share * (points[next] - points[next - 1]);
};

export const sameCurve = (a: Curve, b: Curve) => a.kind === b.kind && a.source === b.source && same(a.points, b.points);
