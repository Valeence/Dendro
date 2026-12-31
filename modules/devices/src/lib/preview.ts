// Stands in for the devices in a browser. `?state=` shows one moment of the page: `none`, `other`,
// `asleep`, `loading`, `error`, `conflict`, `busy` (writes never end), `fail` (writes are refused),
// `mouse` or `headset` (that one alone), `onboard` and `fresh` (no saved profile).
import type { Bank, Devices, HeadsetReading, Levels, Mapping, Memory, MouseReading, MouseTune, Profile } from './devices';
import { curveOf, linkOf } from './tune';

const state = new URLSearchParams(typeof location === 'undefined' ? '' : location.search).get('state');

/** The sensitivities of the mouse: up to each value, by steps of the next. */
const dpi = [100];
for (const [end, step] of [[200, 1], [500, 2], [1000, 5], [2000, 10], [5000, 20], [10000, 50], [20000, 100], [48000, 200]]) {
  while (dpi[dpi.length - 1] < end) dpi.push(dpi[dpi.length - 1] + step);
}
const fast = { point: 1, rapid: 1, enabled: true, force: 5 };
const sensor = (value: number) => ({ x: value, y: value, lod: 2 });
let mouse: MouseReading = {
  wireless: true,
  battery: 79,
  charge: 0,
  onboard: state === 'onboard',
  profile: 1,
  stage: 1,
  tune: { sensor: sensor(800), clicks: [fast, fast], rate: [1000, 2000], surface: 0 },
  speeds: [0b1111, 0b1111111],
  dpi,
  memory: true,
};
let headset: HeadsetReading = {
  battery: 75,
  docked: true,
  mix: 6,
  tune: {
    volume: 7,
    side: 2,
    light: 25,
    gate: 2,
    eq: [curveOf(0, 'clear'), curveOf(1, 'music')],
    mixer: [24, 20, 27, 17, 26].map((level) => ({ level, mute: false })),
  },
};
let levels: Levels = [55, 70, 82, 92].map((level) => ({ level, muted: false }));

const keys: Mapping[] = [
  [128, 1, 0, 1],
  [128, 1, 0, 2],
  [128, 1, 0, 4],
  [128, 1, 0, 8],
  [128, 1, 0, 16],
];
const memory: Memory = {
  image: null,
  banks: [1, 2, 3, 4, 5].map(
    (number): Bank => ({
      number,
      enabled: number < 4,
      default: 1,
      shift: 0,
      stages: [400, 800, 1600, 3200, null].map((value) => value && sensor(value)) as Bank['stages'],
      rate: [1000, 2000],
      clicks: [fast, fast],
      keys: [keys, [keys[0], keys[1], [128, 3, 0, 205], [128, 3, 0, 234], [128, 3, 0, 233]]],
      snap: 0,
      wheel: 0,
      standby: 60,
      sleep: 300,
    }),
  ),
  previous: [null, null, null, null, null],
};
let profiles: Profile[] =
  state === 'fresh'
    ? []
    : [
        { name: 'Jeux de tir', mouse: mouse.tune, headset: { ...headset.tune, volume: null } },
        {
          name: 'Bureau',
          mouse: { ...mouse.tune, sensor: sensor(1600), clicks: [{ ...fast, point: 5 }, { ...fast, point: 5 }] },
          headset: null,
        },
      ];

const absent = { reading: null, problem: null };
const read = (): Devices => {
  const alone = state === 'none' || state === 'other' || state === 'asleep';
  const problem = state === 'other' ? 'otherModel' : state === 'asleep' ? 'asleep' : null;
  return {
    mouse: alone || state === 'headset' ? { reading: null, problem } : { reading: mouse, problem },
    headset: alone || state === 'mouse' ? absent : { reading: headset, problem: null },
    levels: alone || state === 'mouse' ? [null, null, null, null] : levels,
    blocked: state === 'conflict' ? 'conflict' : null,
  };
};

const commands: Record<string, (args: any) => unknown> = {
  devices_setup: () => ({
    profiles,
    letters: Array.from({ length: 26 }, (_, index) => index + 4),
    ioCenter: state === 'headset',
  }),
  devices_read: read,
  devices_memory: () => ({ ...memory }),
  devices_mouse: ({ wanted }: { wanted: MouseTune }) => (mouse = { ...mouse, onboard: false, tune: wanted }),
  devices_activate: ({ place }) => {
    const { default: stage, stages, clicks, rate } = memory.banks[place]!;
    const tune = { ...mouse.tune, sensor: stages[stage]!, clicks, rate: [...mouse.tune.rate] as MouseTune['rate'] };
    tune.rate[linkOf(mouse)] = rate[linkOf(mouse)];
    return (mouse = { ...mouse, onboard: true, profile: place + 1, stage, tune });
  },
  devices_program: ({ wanted }: { wanted: Bank }) => {
    const place = wanted.number - 1;
    memory.previous = memory.previous.map((bank, index) => (index === place ? memory.banks[place] : bank));
    memory.banks = memory.banks.map((bank, index) => (index === place ? wanted : bank));
    return null;
  },
  devices_headset: ({ wanted }) => (headset = { ...headset, tune: wanted }),
  devices_levels: ({ wanted }) => (levels = wanted),
  devices_keyboard: () => null,
  devices_save: ({ profile, old }: { profile: Profile; old: string | null }) => {
    if (profiles.some(({ name }) => name !== old && name.toLowerCase() === profile.name.toLowerCase())) throw 'nameTaken';
    const known = profiles.some(({ name }) => name === old);
    return (profiles = known ? profiles.map((other) => (other.name === old ? profile : other)) : [...profiles, profile]);
  },
  devices_remove: ({ name }) => (profiles = profiles.filter((profile) => profile.name !== name)),
  devices_export: () => true,
  devices_import: () => (profiles = [...profiles, { ...profiles[0], name: `Import ${profiles.length + 1}` }]),
};
const WRITES = ['devices_mouse', 'devices_activate', 'devices_program', 'devices_headset', 'devices_levels'];

export const preview = async (command: string, args: unknown = {}): Promise<unknown> => {
  const writes = WRITES.includes(command);
  if ((state === 'loading' && command === 'devices_read') || (state === 'busy' && writes)) return new Promise(() => undefined);
  await new Promise((resolve) => window.setTimeout(resolve, writes ? 350 : 60));
  if (state === 'error' && command === 'devices_read') throw 'inventory';
  if (state === 'fail' && writes) throw 'restored';
  return structuredClone(commands[command](args));
};
