// Cube field renderer used by components/CubeStage.tsx. Small bevelled cubes
// morph between voxel forms: each cube leaves its slot in the current form,
// flies along a curve with some tumble, and locks into its slot in the next
// form with a slight overshoot and a brief accent glint. Forms that have a
// model (models.ts) are then replaced by the textured mesh behind a scan line.
//
// Plain WebGL2 with one instanced draw call for all cubes. Frames are only
// requested while something is animating, so an idle stage costs nothing.
import { MESH_FRAGMENT, MESH_VERTEX, Rig, loadModel, uploadModel, type MeshBuffers, type StageModel } from './models';

export interface Voxel {
  x: number;
  y: number;
  z: number;
  /** Edge length. */
  s: number;
  /** Grey level from 0 (black) to 1 (white), in display (sRGB) space. */
  tone: number;
  /** Optional RGB colour (0 to 1, sRGB) used instead of the grey tone. */
  color?: [number, number, number];
}

export type FormName = 'cube' | 'camera' | 'folder' | 'cloud' | 'mascot';
export type Quat = [number, number, number, number];

/** Number of cube instances. The mascot's voxel bake is the largest form. */
const CAPACITY = 5000;
const CAMERA_DISTANCE = 6;
const FOV = (30 * Math.PI) / 180;
/** World units visible from top to bottom of the canvas, on the plane z = 0. */
export const VISIBLE_HEIGHT = 2 * CAMERA_DISTANCE * Math.tan(FOV / 2);

export const IDENTITY: Quat = [0, 0, 0, 1];

const qmul = (a: Quat, b: Quat): Quat => [
  a[3] * b[0] + b[3] * a[0] + (a[1] * b[2] - a[2] * b[1]),
  a[3] * b[1] + b[3] * a[1] + (a[2] * b[0] - a[0] * b[2]),
  a[3] * b[2] + b[3] * a[2] + (a[0] * b[1] - a[1] * b[0]),
  a[3] * b[3] - (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]),
];
const qaxis = (x: number, y: number, z: number, angle: number): Quat => {
  const h = angle / 2;
  const s = Math.sin(h);
  return [x * s, y * s, z * s, Math.cos(h)];
};

/**
 * Resting orientation: turned by `yaw` around the vertical axis (negative turns
 * the object to the left), then tilted by `pitch` so it is seen from above.
 */
export const viewQuat = (yaw: number, pitch: number): Quat => qmul(qaxis(1, 0, 0, pitch), qaxis(0, 1, 0, yaw));

/** Default three-quarter view, turned to the left and seen slightly from above. */
export const VIEW: Quat = viewQuat(-0.62, 0.4);

/** The mascot faces the viewer almost head-on, seen slightly from above. */
export const MASCOT_VIEW: Quat = viewQuat(-0.3, 0.17);

/** Size of each form on the stage (longest side, in world units). */
const SPANS: Record<FormName, number> = { mascot: 2.75, cube: 2, folder: 2.5, cloud: 2.4, camera: 2.3 };

// --- Forms ---

// Grey tones used by the procedural forms.
const DARK = 0.2;
const DEEP = 0.11;
const MID = 0.42;
const SOFT = 0.62;
const LIGHT = 0.86;
const WHITE = 0.95;

type RawVoxel = [number, number, number, number | [number, number, number]];

/** Extrudes an ASCII picture (`X` filled, `.` empty) `depth` cubes deep. The first row is the top. */
const relief = (rows: string[], depth: number, tone: (x: number, y: number, z: number) => number): RawVoxel[] => {
  const out: RawVoxel[] = [];
  const h = rows.length;
  rows.forEach((row, r) => {
    for (let x = 0; x < row.length; x += 1) {
      if (row[x] === '.') continue;
      for (let z = 0; z < depth; z += 1) out.push([x, h - 1 - r, z, tone(x, h - 1 - r, z)]);
    }
  });
  return out;
};

// Procedural forms, used when a form has no model file or the mesh program is
// unavailable. Coordinates are in grid units; formVoxels() centres and scales them.
const rawForms: Record<Exclude<FormName, 'mascot'>, () => { voxels: RawVoxel[]; span: number }> = {
  // Puzzle cube made of 3 x 3 x 3 blocks of 2 x 2 x 2 cubes, with a small gap
  // between blocks. Only the outer shell is filled.
  cube: () => {
    const voxels: RawVoxel[] = [];
    for (let x = 0; x < 6; x += 1)
      for (let y = 0; y < 6; y += 1)
        for (let z = 0; z < 6; z += 1) {
          const edge = (v: number) => v === 0 || v === 5;
          if (!edge(x) && !edge(y) && !edge(z)) continue;
          const block = (v: number) => Math.floor(v / 2);
          const gap = (v: number) => v + block(v) * 0.16;
          const corners = [block(x), block(y), block(z)].filter((b) => b !== 1).length;
          voxels.push([gap(x), gap(y), gap(z), corners === 3 ? LIGHT : corners === 2 ? DARK : MID]);
        }
    return { voxels, span: 1.72 };
  },
  // Camera body with the lens facing the viewer.
  camera: () => {
    const voxels: RawVoxel[] = [];
    for (let x = 0; x < 12; x += 1)
      for (let y = 0; y < 6; y += 1)
        for (let z = 0; z < 4; z += 1) {
          const skin = x === 0 || x === 11 || y === 0 || y === 5 || z === 0 || z === 3;
          if (!skin) continue;
          voxels.push([x, y, z, y === 5 ? SOFT : x >= 10 ? DEEP : DARK]);
        }
    // Viewfinder hump, shutter button, flash window.
    for (let x = 4; x < 8; x += 1) for (let z = 1; z < 3; z += 1) voxels.push([x, 6, z, SOFT]);
    for (let x = 9; x < 11; x += 1) voxels.push([x, 6, 2, WHITE]);
    voxels.push([1, 4, 4, WHITE], [2, 4, 4, WHITE]);
    // Lens barrel two cubes deep, with dark glass in the middle.
    for (let x = -3; x <= 3; x += 1)
      for (let y = -3; y <= 3; y += 1) {
        const r = Math.hypot(x, y);
        if (r > 3.2) continue;
        const cx = 6 + x - 0.5;
        const cy = 2.5 + y;
        if (r > 2.1) {
          voxels.push([cx, cy, 4, LIGHT], [cx, cy, 5, LIGHT]);
        } else {
          voxels.push([cx, cy, 4, r < 1.1 ? 0.03 : DEEP]);
        }
      }
    return { voxels, span: 2.25 };
  },
  folder: () => ({
    voxels: [
      ...relief(
        [
          '.XXXXX........',
          'XXXXXXX.......',
          'XXXXXXXXXXXXXX',
          'XXXXXXXXXXXXXX',
          'XXXXXXXXXXXXXX',
          'XXXXXXXXXXXXXX',
          'XXXXXXXXXXXXXX',
          'XXXXXXXXXXXXXX',
          'XXXXXXXXXXXXXX',
          'XXXXXXXXXXXXXX',
        ],
        2,
        () => DARK,
      ),
      // The front flap sits one layer in front of the back panel, shorter and lighter.
      ...relief(
        ['XXXXXXXXXXXXXX', 'XXXXXXXXXXXXXX', 'XXXXXXXXXXXXXX', 'XXXXXXXXXXXXXX', 'XXXXXXXXXXXXXX', 'XXXXXXXXXXXXXX', 'XXXXXXXXXXXXXX'],
        1,
        (_, y) => (y === 6 ? WHITE : LIGHT),
      ).map(([x, y, , t]): RawVoxel => [x, y, 2, t]),
    ],
    span: 2.2,
  }),
  cloud: () => ({
    voxels: relief(
      [
        '.....XXXX.......',
        '....XXXXXX.XX...',
        '..XXXXXXXXXXXX..',
        '.XXXXXXXXXXXXXX.',
        'XXXXXXXXXXXXXXXX',
        'XXXXXXXXXXXXXXXX',
        '.XXXXXXXXXXXXXX.',
      ],
      3,
      (_, y, z) => (y === 0 ? MID : z === 2 ? LIGHT : SOFT),
    ),
    span: 2.3,
  }),
};

const formCache = new Map<FormName, Voxel[]>();

/**
 * Voxels of a procedural form, centred on the origin and scaled so the longest
 * side matches the form's span. The mascot has no procedural form and falls
 * back to the cube. Results are cached.
 */
export const formVoxels = (name: FormName): Voxel[] => {
  const cached = formCache.get(name);
  if (cached) return cached;
  const { voxels, span } = rawForms[name === 'mascot' ? 'cube' : name]();
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  for (const v of voxels)
    for (let a = 0; a < 3; a += 1) {
      const value = v[a] as number;
      min[a] = Math.min(min[a], value);
      max[a] = Math.max(max[a], value);
    }
  const size = Math.max(max[0] - min[0], max[1] - min[1], max[2] - min[2]) + 1;
  const k = span / size;
  const result = voxels.map(([x, y, z, look]): Voxel => ({
    x: (x - (min[0] + max[0]) / 2) * k,
    y: (y - (min[1] + max[1]) / 2) * k,
    z: (z - (min[2] + max[2]) / 2) * k,
    s: k,
    tone: typeof look === 'number' ? look : 0.5,
    color: typeof look === 'number' ? undefined : look,
  }));
  formCache.set(name, result);
  return result;
};

// --- Shaders ---

// Per-instance attributes:
//   aFrom, aTo    position (xyz) and edge length (w) in the start and target forms
//   aSeed         random values (xyz) and the tumble angle in flight (w)
//   aTime         progress at which the cube leaves its slot (x), starts flying (y),
//                 starts locking in (z) and has landed (w)
//   aColA, aColB  colour in the start and target forms
// uP is the shared progress, from 0 to 1.2.
const VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec4 aFrom;
layout(location = 2) in vec4 aTo;
layout(location = 3) in vec4 aSeed;
layout(location = 4) in vec4 aTime;
layout(location = 5) in vec3 aColA;
layout(location = 6) in vec3 aColB;

uniform mat4 uViewProj;
uniform vec4 uQuatA;
uniform vec4 uQuatB;
uniform vec4 uTilt;
uniform float uP;
uniform float uBurst;
uniform float uOvershoot;
uniform float uScan;
uniform float uScanB;
uniform float uScanBand;
uniform float uGap;
uniform float uZoom;

out vec3 vLocal;
out vec3 vWorld;
flat out vec4 vQuat;
out vec3 vColor;
out float vFlash;
out float vScan;
out float vVar;

const float PI = 3.14159265;

vec3 qrot(vec4 q, vec3 v) { return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v); }
vec4 qmul(vec4 a, vec4 b) { return vec4(a.w * b.xyz + b.w * a.xyz + cross(a.xyz, b.xyz), a.w * b.w - dot(a.xyz, b.xyz)); }
vec4 qaxis(vec3 axis, float angle) { float h = angle * 0.5; return vec4(normalize(axis) * sin(h), cos(h)); }
vec4 qnlerp(vec4 a, vec4 b, float t) { if (dot(a, b) < 0.0) b = -b; return normalize(mix(a, b, t)); }
vec3 bez(vec3 a, vec3 b, vec3 c, vec3 d, float t) {
  float u = 1.0 - t;
  return u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
}

void main() {
  vec3 A = qrot(uQuatA, aFrom.xyz);
  vec3 B = qrot(uQuatB, aTo.xyz);
  float sA = aFrom.w;
  float sB = aTo.w;
  vec3 rnd = aSeed.xyz - 0.5;
  vec3 dirA = length(aFrom.xyz) > 1e-3 ? normalize(aFrom.xyz) : normalize(rnd + vec3(0.0, 0.01, 0.0));
  vec3 dirB = length(aTo.xyz) > 1e-3 ? normalize(aTo.xyz) : normalize(rnd.yzx + vec3(0.0, 0.01, 0.0));
  vec3 outV = qrot(uQuatA, dirA * 0.3 + rnd * 0.5) + vec3(0.0, 0.0, 0.34);
  vec3 inV = qrot(uQuatB, dirB * 0.44 + rnd.zxy * 0.34);
  float tl = aTime.x;
  float tf = aTime.y;
  float tm = aTime.z;
  float ta = aTime.w;
  float p = uP;

  vec3 pos;
  vec4 q;
  float size;
  vec3 tone;
  float scan = 0.0;
  if (p <= tl) {
    pos = A; q = uQuatA; size = sA; tone = aColA;
    // While a form is scanned in with setScan(), only cubes above the line are drawn.
    float d = aFrom.y - uScan;
    size *= smoothstep(-0.25 * uScanBand, 0.25 * uScanBand, d);
    scan = 1.0 - smoothstep(0.0, uScanBand, abs(d));
    if (uBurst > 0.5) size = 0.0;
  } else if (p < tf) {
    float s = (p - tl) / (tf - tl);
    float om = 1.0 - s;
    // Leaving eases in. A burst from the centre eases out instead.
    float e = mix(s * s * s, 1.0 - om * om * om * om, uBurst);
    pos = A + outV * e;
    q = uQuatA;
    size = uBurst > 0.5 ? sB * smoothstep(0.0, 0.35, s) : sA;
    tone = uBurst > 0.5 ? aColB : aColA;
  } else if (p < tm) {
    float s = (p - tf) / (tm - tf);
    float e = s * s * (3.0 - 2.0 * s);
    vec3 P0 = A + outV;
    vec3 P3 = B + inV;
    vec3 P1 = P0 + outV * (uBurst > 0.5 ? 0.15 : 0.7);
    vec3 P2 = P3 + inV * 0.9;
    pos = bez(P0, P1, P2, P3, e);
    float spin = aSeed.w * sin(PI * e);
    q = qmul(qaxis(rnd + vec3(0.001, 0.002, 0.003), spin), qnlerp(uQuatA, uQuatB, e));
    // Cubes without a slot in one of the forms have size 0 there, so they grow
    // from or shrink to nothing. Cubes also shrink a little mid-flight.
    size = mix(uBurst > 0.5 ? sB : sA, sB, e) * (1.0 - 0.22 * sin(PI * e));
    tone = uBurst > 0.5 ? aColB : mix(aColA, aColB, step(0.5, e));
  } else if (p < ta) {
    float s = (p - tm) / (ta - tm);
    // Lock-in uses an ease-out-back curve that overshoots the slot slightly.
    float c1 = uOvershoot;
    float c3 = c1 + 1.0;
    float x = s - 1.0;
    float e = 1.0 + c3 * x * x * x + c1 * x * x;
    pos = B + inV * (1.0 - e);
    q = uQuatB; size = sB; tone = aColB;
  } else {
    pos = B; q = uQuatB; size = sB; tone = aColB;
    // During the model reveal the mesh is drawn above uScanB, so only cubes
    // below the line remain.
    float d = uScanB - aTo.y;
    size *= smoothstep(-0.25 * uScanBand, 0.25 * uScanBand, d);
    scan = 1.0 - smoothstep(0.0, uScanBand, abs(d));
  }

  q = qmul(uTilt, q);
  vec3 world = (qrot(uTilt, pos) + qrot(q, aPos * size * uGap)) * uZoom;

  vFlash = p > ta ? exp(-(p - ta) * 34.0) * step(1e-4, sB) : 0.0;
  vScan = scan * step(1e-4, size);
  vVar = fract(abs(aSeed.w) * 7.31 + aSeed.x * 3.7) * 2.0 - 1.0;
  vColor = tone;
  vQuat = q;
  vWorld = world;
  vLocal = aPos;
  gl_Position = size > 1e-4 ? uViewProj * vec4(world, 1.0) : vec4(2.0, 2.0, 2.0, 1.0);
}
`;

const FRAGMENT = `#version 300 es
precision highp float;
flat in vec4 vQuat;
in vec3 vWorld;
in vec3 vLocal;
in vec3 vColor;
in float vFlash;
in float vScan;
in float vVar;

uniform vec3 uCam;
uniform vec3 uKey;
uniform vec3 uFill;
uniform vec3 uAccent;
uniform float uPulse;

out vec4 fragColor;

vec3 qrot(vec4 q, vec3 v) { return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v); }

void main() {
  // The face is the axis with the largest local coordinate. The middle
  // coordinate tells how close the fragment is to an edge, which drives the
  // bevel highlight.
  vec3 a = abs(vLocal) * 2.0;
  float hi = max(a.x, max(a.y, a.z));
  float lo = min(a.x, min(a.y, a.z));
  float mid = a.x + a.y + a.z - hi - lo;
  float bevel = smoothstep(0.82, 0.98, mid);
  vec3 face = a.x >= hi ? vec3(sign(vLocal.x), 0.0, 0.0) : (a.y >= hi ? vec3(0.0, sign(vLocal.y), 0.0) : vec3(0.0, 0.0, sign(vLocal.z)));
  vec3 n = qrot(vQuat, face);
  vec3 v = normalize(uCam - vWorld);

  vec3 base = pow(clamp(vColor, 0.0, 1.0), vec3(2.2));
  float tone = max(base.r, max(base.g, base.b));
  vec3 albedo = base * (1.0 + vVar * 0.07);
  float key = max(dot(n, uKey), 0.0);
  float fill = max(dot(n, uFill), 0.0) * 0.35;
  float sky = 0.5 + 0.5 * n.y;
  vec3 h = normalize(uKey + v);
  float spec = pow(max(dot(n, h), 0.0), 60.0) * 0.25;
  float rim = pow(1.0 - max(dot(n, v), 0.0), 4.0) * 0.12;

  vec3 col = albedo * (0.07 + 0.14 * sky + 1.05 * key + fill);
  // Specular and rim light are reduced on dark cubes, which otherwise look metallic.
  float sheen = mix(0.12, 1.0, smoothstep(0.02, 0.5, tone));
  col += (spec + rim * (0.4 + key)) * sheen;
  float edge = mix(0.1, 1.0, smoothstep(0.02, 0.6, tone));
  col += bevel * (0.05 + 0.18 * key) * edge;
  // Accent from the landing glint, the capture flash and the scan line,
  // weighted toward the edges.
  col += uAccent * (vFlash + uPulse) * (0.05 + 0.95 * bevel);
  col += uAccent * vScan * (0.35 + 1.4 * bevel);
  col = col / (1.0 + col * 0.18);
  fragColor = vec4(pow(max(col, 0.0), vec3(1.0 / 2.2)), 1.0);
}
`;

// --- Field ---

// Lighting shared by the cube and mesh programs. The accent is the studio blue
// in linear RGB.
const KEY_LIGHT = [-0.42, 0.74, 0.52];
const FILL_LIGHT = [0.74, 0.12, 0.66];
const ACCENT_LINEAR = [0.1, 0.42, 1.0];

/** Unit cube geometry with 8 corners and 12 triangles. */
const CORNERS = new Float32Array([
  -0.5, -0.5, -0.5, 0.5, -0.5, -0.5, 0.5, 0.5, -0.5, -0.5, 0.5, -0.5, -0.5, -0.5, 0.5, 0.5, -0.5, 0.5, 0.5, 0.5, 0.5, -0.5,
  0.5, 0.5,
]);
const FACES = new Uint16Array([
  0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 4, 7, 0, 7, 3, 1, 2, 6, 1, 6, 5, 3, 7, 6, 3, 6, 2, 0, 1, 5, 0, 5, 4,
]);

/** Deterministic pseudo-random number in [0, 1) for an index and a salt. */
const rand = (index: number, salt: number): number => {
  const s = Math.sin(index * 127.1 + salt * 311.7) * 43758.5453;
  return s - Math.floor(s);
};

const easeInOutQuad = (t: number): number => (t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2);

const compile = (gl: WebGL2RenderingContext, type: number, source: string): WebGLShader => {
  const shader = gl.createShader(type);
  if (!shader) throw new Error('Could not create a shader');
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(shader) || 'shader error';
    gl.deleteShader(shader);
    throw new Error(log);
  }
  return shader;
};

export interface MorphOptions {
  /** Duration of the whole morph in milliseconds. */
  duration?: number;
  /** Resting orientation of the new form. */
  quat?: Quat;
  /** The cubes burst out of the centre instead of leaving the previous form. */
  burst?: boolean;
  onDone?: () => void;
}

/** Renders the cube field into a canvas and animates it between forms. */
export class CubeField {
  private gl: WebGL2RenderingContext;
  private program: WebGLProgram;
  private vao: WebGLVertexArrayObject;
  private uniforms: Record<string, WebGLUniformLocation | null> = {};
  private buffers: Record<'from' | 'to' | 'seed' | 'time' | 'colA' | 'colB', WebGLBuffer>;
  private from = new Float32Array(CAPACITY * 4);
  private to = new Float32Array(CAPACITY * 4);
  private time = new Float32Array(CAPACITY * 4);
  private colA = new Float32Array(CAPACITY * 3);
  private colB = new Float32Array(CAPACITY * 3);
  private quatA: Quat = VIEW;
  private quatB: Quat = VIEW;
  private progress = 1.2;
  private burst = false;
  private scan = -1e3;
  private scanBand = 0.1;
  private pulse = 0;
  private zoom = 1;
  private tilt = { x: 0, y: 0, tx: 0, ty: 0 };
  private tiltAmount = 1;
  private anim: { start: number; duration: number; onDone?: () => void } | null = null;
  private raf = 0;
  private last = 0;
  private observer: ResizeObserver;
  private lost = false;
  private disposed = false;
  // Textured model that replaces the cubes once revealed (see models.ts).
  // `reveal` goes from 0 (all cubes) to 1 (all mesh).
  private meshProgram: WebGLProgram | null = null;
  private meshUniforms: Record<string, WebGLUniformLocation | null> = {};
  private meshes = new Map<string, MeshBuffers | null>();
  private model: StageModel | null = null;
  private rig: Rig | null = null;
  private reveal = 0;
  private revealAnim: { from: number; to: number; start: number; duration: number; then?: () => void } | null = null;
  private revealedAt: number | null = 0;
  private wanted = 0;
  private pointer = { x: 0, y: 0 };

  constructor(private canvas: HTMLCanvasElement) {
    const gl = canvas.getContext('webgl2', {
      alpha: true,
      antialias: true,
      premultipliedAlpha: true,
      // The language switch transition (lib/languageSweep.ts) copies this canvas with
      // drawImage(), which needs the drawing buffer to be preserved.
      preserveDrawingBuffer: true,
      powerPreference: 'low-power',
    });
    if (!gl) throw new Error('WebGL2 is not available');
    this.gl = gl;

    const program = gl.createProgram();
    if (!program) throw new Error('Could not create the cube program');
    gl.attachShader(program, compile(gl, gl.VERTEX_SHADER, VERTEX));
    gl.attachShader(program, compile(gl, gl.FRAGMENT_SHADER, FRAGMENT));
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) || 'link error');
    this.program = program;
    for (const name of [
      'uViewProj', 'uQuatA', 'uQuatB', 'uTilt', 'uP', 'uBurst', 'uOvershoot', 'uScan', 'uScanB', 'uScanBand', 'uGap', 'uZoom',
      'uCam', 'uKey', 'uFill', 'uAccent', 'uPulse',
    ])
      this.uniforms[name] = gl.getUniformLocation(program, name);

    const vao = gl.createVertexArray();
    if (!vao) throw new Error('Could not create the cube geometry');
    this.vao = vao;
    gl.bindVertexArray(vao);
    const corners = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, corners);
    gl.bufferData(gl.ARRAY_BUFFER, CORNERS, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
    const faces = gl.createBuffer();
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, faces);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, FACES, gl.STATIC_DRAW);

    const instanced = (location: number, size: number, data: Float32Array, usage: number): WebGLBuffer => {
      const buffer = gl.createBuffer();
      if (!buffer) throw new Error('Could not create a cube buffer');
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.bufferData(gl.ARRAY_BUFFER, data, usage);
      gl.enableVertexAttribArray(location);
      gl.vertexAttribPointer(location, size, gl.FLOAT, false, 0, 0);
      gl.vertexAttribDivisor(location, 1);
      return buffer;
    };
    const seed = new Float32Array(CAPACITY * 4);
    for (let i = 0; i < CAPACITY; i += 1) {
      seed[i * 4] = rand(i, 1);
      seed[i * 4 + 1] = rand(i, 2);
      seed[i * 4 + 2] = rand(i, 3);
      // Tumble angle in flight, 2.2 to 6.6 radians in either direction.
      seed[i * 4 + 3] = (rand(i, 4) < 0.5 ? -1 : 1) * (2.2 + rand(i, 5) * 4.4);
    }
    for (let i = 0; i < CAPACITY; i += 1) this.time.set([0.1, 0.2, 0.6, 0.7], i * 4);
    this.buffers = {
      from: instanced(1, 4, this.from, gl.DYNAMIC_DRAW),
      to: instanced(2, 4, this.to, gl.DYNAMIC_DRAW),
      seed: instanced(3, 4, seed, gl.STATIC_DRAW),
      time: instanced(4, 4, this.time, gl.DYNAMIC_DRAW),
      colA: instanced(5, 3, this.colA, gl.DYNAMIC_DRAW),
      colB: instanced(6, 3, this.colB, gl.DYNAMIC_DRAW),
    };
    gl.bindVertexArray(null);

    // Mesh program for the textured models. If it fails, the stage shows cubes only.
    try {
      const mesh = gl.createProgram();
      if (mesh) {
        gl.attachShader(mesh, compile(gl, gl.VERTEX_SHADER, MESH_VERTEX));
        gl.attachShader(mesh, compile(gl, gl.FRAGMENT_SHADER, MESH_FRAGMENT));
        gl.linkProgram(mesh);
        if (gl.getProgramParameter(mesh, gl.LINK_STATUS)) {
          this.meshProgram = mesh;
          for (const name of [
            'uViewProj', 'uParts', 'uFit', 'uQuat', 'uZoom', 'uTexture', 'uCam', 'uKey', 'uFill', 'uAccent',
            'uScanY', 'uSide', 'uBand', 'uTime',
          ])
            this.meshUniforms[name] = gl.getUniformLocation(mesh, name);
        }
      }
    } catch (error) {
      console.warn('The models cannot be drawn here', error);
    }

    gl.enable(gl.DEPTH_TEST);
    gl.enable(gl.CULL_FACE);
    gl.clearColor(0, 0, 0, 0);

    canvas.addEventListener('webglcontextlost', (event) => {
      event.preventDefault();
      this.lost = true;
    });
    this.observer = new ResizeObserver(() => this.resize());
    this.observer.observe(canvas);
    this.resize();
  }

  /** World units per CSS pixel on the z = 0 plane, at the current zoom. */
  get unitsPerPixel(): number {
    return VISIBLE_HEIGHT / Math.max(1, this.canvas.clientHeight) / this.zoom;
  }

  private resize() {
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const width = Math.max(1, Math.round(this.canvas.clientWidth * dpr));
    const height = Math.max(1, Math.round(this.canvas.clientHeight * dpr));
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width;
      this.canvas.height = height;
    }
    this.request();
  }

  private upload(name: 'from' | 'to' | 'time' | 'colA' | 'colB', data: Float32Array) {
    const { gl } = this;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffers[name]);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, data);
  }

  /**
   * Writes `voxels` as the target form. Cube i takes voxel i; surplus cubes get
   * size 0 at a random voxel, so they shrink into the shape and later grow out
   * of it.
   */
  private writeTarget(voxels: Voxel[]) {
    const count = Math.min(voxels.length, CAPACITY);
    for (let i = 0; i < CAPACITY; i += 1) {
      const v = i < count ? voxels[i] : voxels[count ? Math.floor(rand(i, 9) * count) : 0];
      this.to[i * 4] = v ? v.x : 0;
      this.to[i * 4 + 1] = v ? v.y : 0;
      this.to[i * 4 + 2] = v ? v.z : 0;
      this.to[i * 4 + 3] = i < count ? v.s : 0;
      const color = v?.color;
      this.colB[i * 3] = color ? color[0] : v ? v.tone : 0;
      this.colB[i * 3 + 1] = color ? color[1] : v ? v.tone : 0;
      this.colB[i * 3 + 2] = color ? color[2] : v ? v.tone : 0;
    }
  }

  /** Makes the current target the starting form of the next morph. */
  private settle() {
    this.from.set(this.to);
    this.colA.set(this.colB);
    this.quatA = this.quatB;
  }

  /** Shows `voxels` immediately, without a flight. Used with setScan() and before morph(). */
  show(voxels: Voxel[], quat: Quat = VIEW) {
    this.writeTarget(voxels);
    this.quatB = quat;
    this.settle();
    this.upload('from', this.from);
    this.upload('to', this.to);
    this.upload('colA', this.colA);
    this.upload('colB', this.colB);
    this.progress = 0;
    this.burst = false;
    this.anim = null;
    this.request();
  }

  /** Moves the scan line over a form shown with show(). Only cubes above `y` are drawn; null removes the line. */
  setScan(y: number | null, band = 0.1) {
    this.scan = y === null ? -1e3 : y;
    this.scanBand = band;
    this.request();
  }

  /** Animates the cubes from the current form into `voxels`. */
  morph(voxels: Voxel[], options: MorphOptions = {}) {
    const { duration = 1250, quat = VIEW, burst = false, onDone } = options;
    // Shuffle the slots so neighbouring cubes do not stay neighbours across forms.
    const order = voxels.map((_, index) => index).sort((a, b) => rand(a, 21) - rand(b, 21));
    const target = order.map((index) => voxels[index]);
    if (this.progress > 0) this.settle();
    // A burst starts with every cube at the centre.
    if (burst) this.from.fill(0);
    this.writeTarget(target);
    this.quatB = quat;

    let minY = Infinity;
    let maxY = -Infinity;
    let minA = Infinity;
    let maxA = -Infinity;
    for (let i = 0; i < CAPACITY; i += 1) {
      minY = Math.min(minY, this.to[i * 4 + 1]);
      maxY = Math.max(maxY, this.to[i * 4 + 1]);
      minA = Math.min(minA, this.from[i * 4 + 1]);
      maxA = Math.max(maxA, this.from[i * 4 + 1]);
    }
    for (let i = 0; i < CAPACITY; i += 1) {
      // The top of the old form leaves first and the new form fills in from the
      // bottom, with some randomness. Each flight keeps at least 0.16 of the
      // timeline.
      const leave = maxA > minA ? (maxA - this.from[i * 4 + 1]) / (maxA - minA) : 0;
      const arrive = maxY > minY ? (this.to[i * 4 + 1] - minY) / (maxY - minY) : 0;
      let tl = burst ? rand(i, 31) * 0.06 : 0.01 + leave * 0.26 + rand(i, 31) * 0.1;
      let tf = tl + (burst ? 0.1 : 0.08);
      const ta = Math.min(0.985, 0.52 + arrive * 0.34 + rand(i, 32) * 0.11);
      const tm = ta - 0.1;
      if (tm - tf < 0.16) {
        tf = Math.max(0.02, tm - 0.16);
        tl = Math.max(0, tf - 0.08);
      }
      this.time.set([tl, tf, tm, ta], i * 4);
    }
    this.upload('from', this.from);
    this.upload('to', this.to);
    this.upload('colA', this.colA);
    this.upload('colB', this.colB);
    this.upload('time', this.time);
    this.burst = burst;
    this.scan = -1e3;
    this.progress = 0;
    this.anim = { start: performance.now(), duration, onDone };
    this.request();
  }

  /**
   * Switches the stage to the form `name`. A model on display is first scanned
   * back into cubes, the cubes then morph into the new form, and if that form
   * has a model, a downward scan replaces the cubes with it.
   */
  form(name: FormName, options: MorphOptions = {}) {
    // A later call supersedes this one while its model is still loading.
    const ticket = (this.wanted += 1);
    void loadModel(name, SPANS[name]).then((model) => {
      if (this.disposed || ticket !== this.wanted) return;
      const usable = model && this.meshProgram ? model : null;
      // CubeStage requests an instant change when reduced motion is enabled.
      // Skip both scan directions and the rig animation after the reveal.
      if (options.duration === 0) {
        this.setModel(usable);
        this.show(usable?.voxels ?? formVoxels(name), options.quat);
        this.reveal = usable ? 1 : 0;
        this.revealedAt = null;
        options.onDone?.();
        return;
      }
      const build = () => {
        if (this.disposed || ticket !== this.wanted) return;
        this.setModel(usable);
        this.morph(usable ? usable.voxels : formVoxels(name), {
          ...options,
          onDone: () => {
            options.onDone?.();
            // Short delay so the lock-in glints show before the reveal starts.
            if (usable && ticket === this.wanted) this.animateReveal(1, 1050, 240);
          },
        });
      };
      if (this.model && this.reveal > 0) this.animateReveal(0, 560, 0, build);
      else build();
    });
  }

  private setModel(model: StageModel | null) {
    this.model = model;
    this.rig = model ? new Rig(model) : null;
    this.reveal = 0;
    this.revealAnim = null;
    if (model && !this.meshes.has(model.name)) this.meshes.set(model.name, uploadModel(this.gl, model));
  }

  private animateReveal(to: number, duration: number, delay: number, then?: () => void) {
    this.revealAnim = { from: this.reveal, to, start: performance.now() + delay, duration, then };
    this.request();
  }

  /** Flashes the accent colour over every cube. Called when a capture is taken. */
  flash() {
    this.pulse = 1;
    this.request();
  }

  /** Pointer position from -1 to 1 on each axis. The object tilts toward it. */
  setPointer(x: number, y: number) {
    this.tilt.tx = x;
    this.tilt.ty = y;
    this.pointer = { x, y };
    this.request();
  }

  /** Scales the pointer tilt. The intro sets 0 to keep the sampled wordmark flat. */
  setTiltAmount(amount: number) {
    this.tiltAmount = amount;
  }

  setZoom(zoom: number) {
    this.zoom = zoom;
    this.request();
  }

  private request() {
    if (this.raf || this.disposed) return;
    this.raf = requestAnimationFrame((now) => this.frame(now));
  }

  private frame(now: number) {
    this.raf = 0;
    if (this.disposed || this.lost) return;
    const dt = Math.min(0.05, this.last ? (now - this.last) / 1000 : 0.016);
    this.last = now;
    let busy = false;

    if (this.anim) {
      // Progress runs to 1.2 so the last lock-in glints can fade out.
      const t = ((now - this.anim.start) / this.anim.duration) * 1.2;
      this.progress = Math.min(1.2, Math.max(0, t));
      if (t >= 1.2) {
        const done = this.anim.onDone;
        this.anim = null;
        done?.();
      } else busy = true;
    }
    const ease = 1 - Math.exp(-dt * 6);
    this.tilt.x += (this.tilt.tx - this.tilt.x) * ease;
    this.tilt.y += (this.tilt.ty - this.tilt.y) * ease;
    if (Math.abs(this.tilt.tx - this.tilt.x) + Math.abs(this.tilt.ty - this.tilt.y) > 0.002) busy = true;
    if (this.pulse > 0) {
      this.pulse = Math.max(0, this.pulse - dt * 2.6);
      busy = true;
    }
    if (this.revealAnim) {
      const a = this.revealAnim;
      const t = Math.min(1, Math.max(0, (now - a.start) / a.duration));
      this.reveal = a.from + (a.to - a.from) * easeInOutQuad(t);
      busy = true;
      if (t >= 1) {
        this.revealAnim = null;
        this.reveal = a.to;
        if (a.to === 1) this.revealedAt = now;
        a.then?.();
      }
    }
    if (this.rig && this.revealedAt !== null) {
      const shown = this.reveal >= 1 && !this.revealAnim;
      const moving = this.rig.update(dt, this.pointer, shown, shown ? (now - this.revealedAt) / 1000 : 0);
      if (moving && this.reveal > 0) busy = true;
    }

    this.draw(now / 1000);
    if (busy) this.request();
    else this.last = 0;
  }

  private draw(time = 0) {
    const { gl, uniforms: u } = this;
    const width = this.canvas.width;
    const height = this.canvas.height;
    gl.viewport(0, 0, width, height);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.useProgram(this.program);

    const aspect = width / height;
    const f = 1 / Math.tan(FOV / 2);
    const near = 0.5;
    const far = 30;
    // Perspective projection with the camera on the +z axis, looking at the origin.
    const viewProj = new Float32Array([
      f / aspect, 0, 0, 0,
      0, f, 0, 0,
      0, 0, (far + near) / (near - far), -1,
      0, 0, (2 * far * near) / (near - far) + CAMERA_DISTANCE * ((far + near) / (far - near)), CAMERA_DISTANCE,
    ]);
    gl.uniformMatrix4fv(u.uViewProj, false, viewProj);
    gl.uniform4fv(u.uQuatA, this.quatA);
    gl.uniform4fv(u.uQuatB, this.quatB);
    // The mascot's rig turns its head toward the pointer, so the body only leans slightly.
    const lean = this.tiltAmount * (this.model?.name === 'mascot' ? 0.3 : 1);
    const tilt = qmul(qaxis(1, 0, 0, this.tilt.y * 0.16 * lean), qaxis(0, 1, 0, this.tilt.x * 0.3 * lean));
    // Model reveal: cubes are drawn below the scan line and the mesh above it.
    const model = this.model;
    const mesh = model ? this.meshes.get(model.name) : null;
    const scanning = Boolean(model && mesh && this.reveal > 0);
    const band = model ? (model.maxY - model.minY) * 0.045 : this.scanBand;
    const scanY = model ? model.maxY + band - this.reveal * (model.maxY - model.minY + band * 2) : 0;
    // Narrow canvases zoom out so the whole object stays visible.
    const zoom = this.zoom * Math.min(1, aspect / 0.95);
    gl.uniform4fv(u.uTilt, tilt);
    gl.uniform1f(u.uP, this.progress);
    gl.uniform1f(u.uBurst, this.burst ? 1 : 0);
    gl.uniform1f(u.uOvershoot, 1.25);
    gl.uniform1f(u.uScan, this.scan);
    gl.uniform1f(u.uScanB, scanning ? scanY : 1e3);
    gl.uniform1f(u.uScanBand, scanning ? band : this.scanBand);
    gl.uniform1f(u.uGap, 0.93);
    gl.uniform1f(u.uZoom, zoom);
    gl.uniform3f(u.uCam, 0, 0, CAMERA_DISTANCE);
    gl.uniform3fv(u.uKey, KEY_LIGHT);
    gl.uniform3fv(u.uFill, FILL_LIGHT);
    gl.uniform3fv(u.uAccent, ACCENT_LINEAR);
    gl.uniform1f(u.uPulse, this.pulse * this.pulse);

    // Skip the cube pass once the model is fully revealed.
    if (!(scanning && this.reveal >= 1)) {
      gl.bindVertexArray(this.vao);
      gl.drawElementsInstanced(gl.TRIANGLES, 36, gl.UNSIGNED_SHORT, 0, CAPACITY);
      gl.bindVertexArray(null);
    }

    if (scanning && model && mesh && this.meshProgram && this.rig) {
      const m = this.meshUniforms;
      gl.useProgram(this.meshProgram);
      // Blockbench faces are meant to be visible from both sides.
      gl.disable(gl.CULL_FACE);
      gl.uniformMatrix4fv(m.uViewProj, false, viewProj);
      gl.uniformMatrix4fv(m.uParts, false, this.rig.data);
      gl.uniform4f(m.uFit, model.centre[0], model.centre[1], model.centre[2], model.scale);
      gl.uniform4fv(m.uQuat, qmul(tilt, this.quatB));
      gl.uniform1f(m.uZoom, zoom);
      gl.uniform3f(m.uCam, 0, 0, CAMERA_DISTANCE);
      gl.uniform3fv(m.uKey, KEY_LIGHT);
      gl.uniform3fv(m.uFill, FILL_LIGHT);
      gl.uniform3fv(m.uAccent, ACCENT_LINEAR);
      gl.uniform1f(m.uScanY, scanY);
      gl.uniform1f(m.uSide, this.revealAnim ? (this.revealAnim.to === 1 ? 1 : 2) : 0);
      gl.uniform1f(m.uBand, band);
      gl.uniform1f(m.uTime, time % 1000);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, mesh.texture);
      gl.uniform1i(m.uTexture, 0);
      gl.bindVertexArray(mesh.vao);
      gl.drawElements(gl.TRIANGLES, mesh.count, gl.UNSIGNED_INT, 0);
      gl.bindVertexArray(null);
      gl.enable(gl.CULL_FACE);
    }
  }

  dispose() {
    this.disposed = true;
    cancelAnimationFrame(this.raf);
    this.observer.disconnect();
    this.gl.getExtension('WEBGL_lose_context')?.loseContext();
  }
}

/**
 * Converts the text of `element` into voxels at its on-screen position. The
 * glyphs are drawn on an offscreen canvas and sampled on a grid `rows` cells
 * high; each cell with enough ink becomes a cube. Positions are in the world
 * units of a field whose canvas covers `stage`.
 */
export const sampleText = (
  element: HTMLElement,
  stage: DOMRect,
  unitsPerPixel: number,
  rows = 9,
): Voxel[] => {
  const box = element.getBoundingClientRect();
  if (box.width < 2 || box.height < 2) return [];
  const styles = getComputedStyle(element);
  const scale = 2;
  const canvas = document.createElement('canvas');
  canvas.width = Math.ceil(box.width * scale);
  canvas.height = Math.ceil(box.height * scale);
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  if (!ctx) return [];
  ctx.scale(scale, scale);
  ctx.font = `${styles.fontWeight} ${styles.fontSize} ${styles.fontFamily}`;
  const stretched = ctx as CanvasRenderingContext2D & { fontStretch?: string; letterSpacing?: string };
  // Canvas text only takes keyword stretches; 'expanded' is the wordmark's 125%.
  stretched.fontStretch = 'expanded';
  stretched.letterSpacing = styles.letterSpacing === 'normal' ? '0px' : styles.letterSpacing;
  ctx.textBaseline = 'alphabetic';
  ctx.fillStyle = '#fff';
  const text = styles.textTransform === 'uppercase' ? (element.textContent || '').toUpperCase() : element.textContent || '';
  const metrics = ctx.measureText(text);
  const ascent = metrics.actualBoundingBoxAscent;
  const descent = metrics.actualBoundingBoxDescent;
  // Centre the glyphs vertically in the element's box, as the line box does.
  const baseline = (box.height + ascent - descent) / 2;
  ctx.fillText(text, (box.width - metrics.width) / 2, baseline);

  const cell = (ascent + descent) / rows;
  const top = baseline - ascent;
  const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
  const voxels: Voxel[] = [];
  const cols = Math.ceil(box.width / cell);
  for (let r = 0; r < rows; r += 1)
    for (let c = 0; c < cols; c += 1) {
      let ink = 0;
      let samples = 0;
      const x0 = Math.floor(c * cell * scale);
      const y0 = Math.floor((top + r * cell) * scale);
      const span = Math.max(1, Math.floor(cell * scale));
      for (let y = y0; y < y0 + span; y += 2)
        for (let x = x0; x < x0 + span; x += 2) {
          if (x < 0 || y < 0 || x >= canvas.width || y >= canvas.height) continue;
          ink += data[(y * canvas.width + x) * 4 + 3];
          samples += 1;
        }
      if (!samples || ink / samples / 255 < 0.42) continue;
      const px = box.left + (c + 0.5) * cell - (stage.left + stage.width / 2);
      const py = stage.top + stage.height / 2 - (box.top + top + (r + 0.5) * cell);
      voxels.push({ x: px * unitsPerPixel, y: py * unitsPerPixel, z: 0, s: cell * unitsPerPixel, tone: 0.9 });
    }
  return voxels.slice(0, CAPACITY);
};
