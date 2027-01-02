// What a browser shows, where there is no PC to read. `?state=` starts from one of the states below,
// `?hardware=empty` is a PC that says nothing about itself, and
// `?hardware=asus` has the motherboard whose BIOS Dendro can look up.
import type { Component, Entry, Found, Hardware, Installed, Offer, Outcome, Place, Published, State, Step } from './components';

const query = new URLSearchParams(typeof location === 'undefined' ? '' : location.search);
const GB = 1024 ** 3;

const hardware: Hardware = {
  processor: { name: 'Intel Core i7-14700K', cores: 20, threads: 28, megahertz: 3400 },
  graphics: [
    {
      name: 'NVIDIA GeForce RTX 4070 SUPER',
      provider: 'NVIDIA',
      version: '32.0.15.9100',
      date: '2026-09-22',
      memory: 12 * GB,
      support: 'nvidia',
    },
    {
      name: 'Intel UHD Graphics 770',
      provider: 'Intel Corporation',
      version: '32.0.101.7082',
      date: '2026-07-08',
      memory: null,
      support: 'intel',
    },
  ],
  board: {
    maker: 'Micro-Star International Co., Ltd.',
    model: 'MAG Z790 TOMAHAWK WIFI',
    system: '',
    bios: 'H.C0',
    biosDate: '2026-08-14',
    support: 'msi',
    updates: false,
    uefi: true,
    encrypted: true,
  },
  memory: {
    total: 32 * GB,
    modules: [1, 2].map(() => ({ size: 16 * GB, kind: 'DDR5', speed: 6000, maker: 'Kingston', part: 'KF560C36-16' })),
    slots: 4,
  },
  drives: [
    { name: 'Samsung SSD 980 PRO 2TB', size: 2_000_398_934_016, kind: 'nvme' },
    { name: 'CT1000MX500SSD1', size: 1_000_204_886_016, kind: 'ssd' },
    { name: 'Seagate Portable', size: 4_000_787_030_016, kind: 'usb' },
  ],
  screens: [
    { name: 'LG ULTRAGEAR', width: 2560, height: 1440, refresh: 165 },
    { name: 'DELL P2419H', width: 1920, height: 1080, refresh: 60 },
  ],
  network: [
    card('Intel(R) Wi-Fi 6E AX211 160MHz', 'Intel', '23.90.0.4', '2026-03-12'),
    card('Intel(R) Ethernet Controller I226-V', 'Intel', '2.1.4.3', '2026-02-05'),
  ],
  sound: [
    card('Realtek USB Audio', 'Realtek Semiconductor Corp.', '6.4.0.2421', '2026-01-17'),
    card('NVIDIA High Definition Audio', 'NVIDIA Corporation', '1.4.5.6', '2026-08-30'),
    card('AVerMedia Live Gamer 4K', 'AVerMedia', '2.1.0.14', '2025-10-08'),
  ],
};
function card(name: string, provider: string, version: string, date: string) {
  return { name, provider, version, date, memory: null, support: null };
}
const nothing: Hardware = {
  processor: { name: '', cores: 0, threads: 0, megahertz: 0 },
  graphics: [],
  board: { maker: '', model: '', system: '', bios: '', biosDate: '', support: null, updates: false, uefi: false, encrypted: false },
  memory: { total: 0, modules: [], slots: 0 },
  drives: [],
  screens: [],
  network: [],
  sound: [],
};

const asus: Hardware = {
  ...hardware,
  board: {
    maker: 'ASUSTeK COMPUTER INC.',
    model: 'TUF GAMING B850-PLUS WIFI',
    system: '',
    bios: '1804',
    biosDate: '2026-09-15',
    support: 'asus',
    updates: true,
    uefi: true,
    encrypted: false,
  },
};
const published: Published = { version: '1817', date: '2026-12-24', standing: 'newer' };
const places: Place[] = [
  { letter: 'E', kind: 'usb', name: 'CLE', free: 28 * 1000 ** 3 },
  { letter: 'C', kind: 'nvme', name: '', free: 612 * 1000 ** 3 },
];

const offer = (place: number, device: string, maker: string, from: string, to: string, more: Partial<Offer> = {}): Offer => ({
  key: `offer-${place}`,
  title: `${maker} - ${to}`,
  device,
  place,
  maker,
  site: null,
  from,
  to,
  optional: true,
  reason: null,
  ...more,
});
const line = (part: Component['part'], name: string, place: number | null, more: Partial<Component>): Component => ({
  part,
  name,
  place,
  site: null,
  from: '',
  to: '',
  date: '',
  standing: 'windows',
  page: !!more.site,
  ...more,
});
const components: Component[] = [
  line('graphics', 'NVIDIA GeForce RTX 4070 SUPER', 0, {
    site: 'nvidia',
    from: '591.00',
    to: '621.47',
    date: '2026-12-16',
    standing: 'newer',
  }),
  line('graphics', 'Intel UHD Graphics 770', 5, {
    site: 'intel',
    from: '32.0.101.7082',
    to: '32.0.101.7082',
    date: '2026-07-08',
    standing: 'current',
  }),
  line('chipset', 'Intel Z790', null, { site: 'msi', standing: 'look' }),
  line('ethernet', 'Intel Ethernet Controller I226-V', 6, {
    site: 'intel',
    from: '2.1.4.3',
    to: '2.1.5.7',
    date: '2026-11-04',
    standing: 'newer',
  }),
  line('wifi', 'Intel Wi-Fi 6E AX211 160MHz', 1, {
    site: 'intel',
    from: '23.90.0.4',
    to: '23.140.0.3',
    date: '2026-10-20',
    standing: 'newer',
  }),
  line('bluetooth', 'Intel Wireless Bluetooth', 2, { site: 'intel', from: '23.90.0.8', standing: 'silent' }),
  line('sound', 'Realtek USB Audio', 4, { site: 'msi', from: '6.4.0.2421', standing: 'look' }),
  line('video', 'AVerMedia Live Gamer 4K', null, { from: '2.1.0.14', standing: 'windows' }),
];
const refused = { key: '', optional: true };
const found: Found = {
  offers: [
    offer(0, 'NVIDIA GeForce RTX 4070 SUPER', 'NVIDIA', '32.0.15.9100', '32.0.16.2147'),
    offer(1, 'Intel(R) Wi-Fi 6E AX211 160MHz', 'Intel Corporation', '23.90.0.4', '23.140.0.3', {
      optional: false,
    }),
    offer(2, 'Intel(R) Wireless Bluetooth(R)', 'Intel Corporation', '23.90.0.8', '23.140.0.3'),
    offer(3, 'Intel(R) Management Engine Interface', 'Intel', '2406.5.5.0', '2433.6.3.0', { ...refused, reason: 'sensitive' }),
    offer(4, 'Realtek USB Audio', 'Realtek', '6.4.0.2421', '6.4.0.2380', { ...refused, reason: 'older' }),
  ],
  components,
  missing: ['SM Bus Controller'],
  partial: false,
  restart: false,
};
const upToDate = components.map((item) => ({ ...item, from: item.to, standing: 'current' as const })).filter((item) => item.to);
/** With the board whose Realtek drivers Dendro can install. */
const withAsus: Found = {
  ...found,
  offers: [
    offer(1, 'Realtek 8922AE WiFi 7 PCI-E NIC', 'Realtek', '6102.24.1.0', '6102.24.9.0', { site: 'asus' }),
    offer(7, 'Realtek Gaming 2.5GbE Family Controller', 'Realtek', '1125.1.0.0', '1125.9.0.0', { site: 'asus' }),
  ],
  components: [
    components[0],
    line('chipset', 'AMD B850', null, { site: 'amd', to: '8.1.2.3', date: '2026-11-26', standing: 'latest' }),
    line('ethernet', 'Realtek Gaming 2.5GbE Family Controller', 7, {
      site: 'asus',
      from: '1125.1.0.0',
      to: '1125.9.0.0',
      date: '2026-12-18',
      standing: 'newer',
    }),
    line('wifi', 'Realtek 8922AE WiFi 7 PCI-E NIC', 1, {
      site: 'asus',
      from: '6102.24.1.0',
      to: '6102.24.9.0',
      date: '2026-08-04',
      standing: 'newer',
    }),
  ],
  missing: [],
};
const answer = query.get('hardware') === 'asus' ? withAsus : found;
const installed: Installed[] = [...hardware.graphics, ...hardware.network, ...hardware.sound].map((item, index) => ({
  key: `driver-${index}`,
  name: item.name,
  provider: item.provider,
  version: item.version,
  date: item.date,
}));
const day = (text: string) => Date.parse(text) / 1000;
const history: Entry[] = [
  {
    at: day('2026-11-18T19:42:00'),
    kind: 'install',
    name: 'Intel(R) Wi-Fi 6E AX211 160MHz',
    from: '23.60.1.2',
    to: '23.90.0.4',
    outcome: 'done',
    backup: 'preview',
    restart: true,
  },
  {
    at: day('2026-10-02T21:10:00'),
    kind: 'return',
    name: 'NVIDIA High Definition Audio',
    from: '1.4.6.0',
    to: '1.4.5.6',
    outcome: 'done',
    backup: null,
    restart: false,
  },
  {
    at: day('2026-10-02T20:31:00'),
    kind: 'install',
    name: 'Intel(R) Wireless Bluetooth(R)',
    from: '23.90.0.8',
    to: '23.110.0.4',
    outcome: 'download',
    backup: 'preview',
    restart: false,
  },
];

const idle: State = {
  phase: 'idle',
  progress: null,
  found: null,
  failure: null,
  installed,
  history,
  outcome: null,
};
const ended = (patch: Partial<Outcome>): Outcome => ({ kind: 'install', status: 'done', done: 2, of: 2, restart: false, ...patch });
const starts: Record<string, Partial<State>> = {
  found: { found: answer },
  none: { found: { offers: [], components: upToDate, missing: [], partial: false, restart: false } },
  nothing: { found: { offers: [], components: [], missing: [], partial: false, restart: false } },
  only: { found: { ...found, offers: found.offers.filter((item) => item.reason) } },
  partial: { found: { ...found, partial: true } },
  restart: { found: { ...found, restart: true } },
  searching: { phase: 'searching' },
  failed: { failure: { cause: 'connection', code: 0x8024402c } },
  service: { found: { ...found, offers: [], missing: [] }, failure: { cause: 'service', code: 0x8024002e } },
  installing: { phase: 'installing', progress: { step: 'download', at: 1, of: 2 } },
  returning: { phase: 'returning', progress: { step: 'install', at: 0, of: 0 } },
  done: { outcome: ended({ status: 'restart', restart: true }) },
  waiting: { outcome: ended({ status: 'restart', done: 1, of: 3, restart: true }) },
  stopped: { outcome: ended({ status: 'backup', done: 0 }) },
  declined: { found, outcome: ended({ status: 'declined', done: 0 }) },
  noPrevious: { outcome: ended({ kind: 'return', status: 'noPrevious', done: 0, of: 1 }) },
  fresh: { installed: [], history: [] },
};

let state: State = { ...idle, ...starts[query.get('state') ?? ''] };
const listeners = new Set<(state: State) => void>();
const change = (patch: Partial<State>) => {
  state = { ...state, ...patch };
  listeners.forEach((listener) => listener(state));
};
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

const operate = async (phase: 'installing' | 'returning', rows: Entry[]) => {
  change({ phase, outcome: null });
  const steps: Step[] = phase === 'installing' ? ['download', 'install'] : ['install'];
  for (const step of ['permission', 'checking', 'backup'] as const) {
    change({ progress: { step, at: 0, of: 0 } });
    await wait(700);
  }
  for (const [index] of rows.entries()) {
    for (const step of steps) {
      change({ progress: { step, at: index + 1, of: rows.length } });
      await wait(700);
    }
  }
  change({
    phase: 'idle',
    progress: null,
    found: null,
    history: [...rows, ...state.history],
    outcome: ended({ kind: rows[0].kind, done: rows.length, of: rows.length }),
  });
};
const now = () => Math.floor(Date.now() / 1000);

export const preview = {
  watch: (onState: (state: State) => void) => {
    listeners.add(onState);
    return () => void listeners.delete(onState);
  },
  commands: {
    state: () => Promise.resolve(state),
    hardware: () => Promise.resolve({ empty: nothing, asus }[query.get('hardware') ?? ''] ?? hardware),
    search: async () => {
      change({ phase: 'searching', outcome: null, failure: null });
      void wait(1600).then(() => change({ phase: 'idle', found: answer }));
    },
    install: async (keys: string[]) => {
      const rows = answer.offers
        .filter(({ key }) => keys.includes(key))
        .map((item): Entry => ({
          at: now(),
          kind: 'install',
          name: item.device,
          from: item.from,
          to: item.to,
          outcome: 'done',
          backup: 'preview',
          restart: false,
        }));
      void operate('installing', rows);
    },
    goBack: async (key: string) => {
      const item = installed.find((driver) => driver.key === key)!;
      void operate('returning', [
        { at: now(), kind: 'return', name: item.name, from: item.version, to: '', outcome: 'done', backup: 'preview', restart: false },
      ]);
    },
    openBackup: (_folder: string) => Promise.resolve(),
    page: (_index: number, _language: string) => Promise.resolve(),
    support: (_maker: string, _language: string) => Promise.resolve(),
    biosSearch: () => wait(900).then(() => published),
    biosPlaces: () => Promise.resolve(places),
    biosPrepare: (_version: string, _letter: string) => wait(2400).then(() => undefined),
    biosRestart: () => Promise.resolve(),
  },
};
