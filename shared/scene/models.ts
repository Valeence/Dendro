// Textured models shown in place of the cube forms. Each model in
// shared/models/<name>.json contains triangles, a texture atlas, the rigid
// parts that can rotate, and a voxel bake of its surface. The cube field first
// builds the object from the bake in grey cubes, then a scan line replaces the
// cubes with the textured mesh. Switching to another form runs the scan in
// reverse, with the colours fading to grey ahead of the line.

import cameraModel from '../models/camera.json?url';
import cameraTexture from '../models/camera.png';
import cloudModel from '../models/cloud.json?url';
import cloudTexture from '../models/cloud.png';
import cubeModel from '../models/cube.json?url';
import cubeTexture from '../models/cube.png';
import folderModel from '../models/folder.json?url';
import folderTexture from '../models/folder.png';
import mascotModel from '../models/mascot.json?url';
import mascotTexture from '../models/mascot.png';
import type { FormName } from './cubes';

/** Address of each model and of its texture. */
const FILES: Record<FormName, [model: string, texture: string]> = {
  camera: [cameraModel, cameraTexture],
  cloud: [cloudModel, cloudTexture],
  cube: [cubeModel, cubeTexture],
  folder: [folderModel, folderTexture],
  mascot: [mascotModel, mascotTexture],
};

export interface ModelPart {
  name: string;
  parent: number;
  pivot: [number, number, number];
}

interface ModelFile {
  name: string;
  parts: ModelPart[];
  positions: number[];
  uvs: number[];
  /** Part index of each vertex. */
  part: number[];
  indices: number[];
  /** Voxel bake: six numbers per voxel, the grid cell (x, y, z) then its colour (r, g, b, 0 to 255). */
  voxels: { cell: number; origin: [number, number, number]; data: number[] };
}

export interface ModelVoxel {
  x: number;
  y: number;
  z: number;
  s: number;
  tone: number;
}

/** A loaded model scaled to the stage, with its voxel bake converted to cubes. */
export interface StageModel {
  name: string;
  parts: ModelPart[];
  voxels: ModelVoxel[];
  /** Model units to stage units: (p - centre) * scale. */
  centre: [number, number, number];
  scale: number;
  /** Vertical extent on the stage. */
  minY: number;
  maxY: number;
  file: ModelFile;
  image: HTMLImageElement;
}

/** Rigid parts per model, the size of the shader's part matrix array. */
export const MAX_PARTS = 8;

const cache = new Map<string, Promise<StageModel | null>>();

const loadImage = (url: string): Promise<HTMLImageElement> =>
  new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error(`Could not load ${url}`));
    image.src = url;
  });

/**
 * Loads the model `name` and fits it so its longest side spans `span` stage
 * units. Resolves to null when it fails to load.
 * Results are cached per name and span.
 */
export const loadModel = (name: FormName, span: number): Promise<StageModel | null> => {
  const key = `${name}@${span}`;
  let pending = cache.get(key);
  if (!pending) {
    pending = (async () => {
      try {
        const [model, texture] = FILES[name];
        const response = await fetch(model);
        if (!response.ok) return null;
        const file = (await response.json()) as ModelFile;
        const image = await loadImage(texture);
        const { cell, origin, data } = file.voxels;
        const min = [Infinity, Infinity, Infinity];
        const max = [-Infinity, -Infinity, -Infinity];
        for (let i = 0; i + 5 < data.length; i += 6)
          for (let a = 0; a < 3; a += 1) {
            const p = origin[a] + (data[i + a] + 0.5) * cell;
            min[a] = Math.min(min[a], p);
            max[a] = Math.max(max[a], p);
          }
        const centre: [number, number, number] = [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2];
        const scale = span / (Math.max(max[0] - min[0], max[1] - min[1], max[2] - min[2]) + cell);
        const voxels: ModelVoxel[] = [];
        for (let i = 0; i + 5 < data.length; i += 6) {
          // The bake is shown in greys (the luma of each voxel); colour only
          // appears once the textured mesh is revealed.
          const grey = (0.2126 * data[i + 3] + 0.7152 * data[i + 4] + 0.0722 * data[i + 5]) / 255;
          voxels.push({
            x: (origin[0] + (data[i] + 0.5) * cell - centre[0]) * scale,
            y: (origin[1] + (data[i + 1] + 0.5) * cell - centre[1]) * scale,
            z: (origin[2] + (data[i + 2] + 0.5) * cell - centre[2]) * scale,
            s: cell * scale,
            tone: 0.1 + grey * 0.84,
          });
        }
        return {
          name,
          parts: file.parts.slice(0, MAX_PARTS),
          voxels,
          centre,
          scale,
          minY: (min[1] - cell / 2 - centre[1]) * scale,
          maxY: (max[1] + cell / 2 - centre[1]) * scale,
          file,
          image,
        };
      } catch (error) {
        console.warn(`Model ${name} is not available`, error);
        return null;
      }
    })();
    cache.set(key, pending);
  }
  return pending;
};

// --- Drawing ---

export const MESH_VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec2 aUv;
layout(location = 2) in float aPart;

uniform mat4 uViewProj;
uniform mat4 uParts[${MAX_PARTS}];
uniform vec4 uFit;
uniform vec4 uQuat;
uniform float uZoom;

out vec2 vUv;
out vec3 vWorld;
out float vModelY;

vec3 qrot(vec4 q, vec3 v) { return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v); }

void main() {
  vec4 placed = uParts[int(aPart + 0.5)] * vec4(aPos, 1.0);
  vec3 model = (placed.xyz - uFit.xyz) * uFit.w;
  vec3 world = qrot(uQuat, model) * uZoom;
  vUv = aUv;
  vWorld = world;
  vModelY = model.y;
  gl_Position = uViewProj * vec4(world, 1.0);
}
`;

export const MESH_FRAGMENT = `#version 300 es
precision highp float;
in vec2 vUv;
in vec3 vWorld;
in float vModelY;

uniform sampler2D uTexture;
uniform vec3 uCam;
uniform vec3 uKey;
uniform vec3 uFill;
uniform vec3 uAccent;
// Scan line. The mesh is only drawn above uScanY. uSide is 1 while the line
// moves down (reveal), 2 while it moves up (hide) and 0 when there is no line.
uniform float uScanY;
uniform float uSide;
uniform float uBand;
uniform float uTime;

out vec4 fragColor;

void main() {
  float above = vModelY - uScanY;
  if (uSide > 0.5 && above < 0.0) discard;
  vec4 texel = texture(uTexture, vUv);
  if (texel.a < 0.5) discard;

  vec3 n = normalize(cross(dFdx(vWorld), dFdy(vWorld)));
  vec3 v = normalize(uCam - vWorld);
  if (dot(n, v) < 0.0) n = -n;

  vec3 albedo = pow(texel.rgb, vec3(2.2));
  float grey = dot(albedo, vec3(0.2126, 0.7152, 0.0722));
  // While hiding, colours fade to grey ahead of the rising line.
  if (uSide > 1.5) albedo = mix(vec3(grey), albedo, smoothstep(0.0, uBand * 5.0, above));

  float key = max(dot(n, uKey), 0.0);
  float fill = max(dot(n, uFill), 0.0) * 0.3;
  float sky = 0.5 + 0.5 * n.y;
  vec3 col = albedo * (0.34 + 0.2 * sky + 0.74 * key + fill);

  if (uSide > 0.5) {
    // Accent highlight just above the line: a bright edge, then moving scan
    // lines that fade out a few band widths higher.
    float fresh = 1.0 - smoothstep(0.0, uBand * 3.4, above);
    float edge = 1.0 - smoothstep(0.0, uBand * 0.35, above);
    float lines = step(0.55, fract(vModelY / (uBand * 0.42) - uTime * 2.4));
    col += uAccent * (edge * 1.5 + lines * fresh * 0.4);
  }
  col = col / (1.0 + col * 0.18);
  fragColor = vec4(pow(max(col, 0.0), vec3(1.0 / 2.2)), 1.0);
}
`;

export interface MeshBuffers {
  vao: WebGLVertexArrayObject;
  texture: WebGLTexture;
  count: number;
}

/** Uploads a model's geometry and texture. Returns null if the WebGL objects cannot be created. */
export const uploadModel = (gl: WebGL2RenderingContext, model: StageModel): MeshBuffers | null => {
  const vao = gl.createVertexArray();
  const texture = gl.createTexture();
  if (!vao || !texture) return null;
  const { file } = model;
  gl.bindVertexArray(vao);
  const attribute = (location: number, size: number, data: number[]) => {
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(location);
    gl.vertexAttribPointer(location, size, gl.FLOAT, false, 0, 0);
  };
  attribute(0, 3, file.positions);
  attribute(1, 2, file.uvs);
  attribute(2, 1, file.part.map((index) => Math.min(index, MAX_PARTS - 1)));
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(file.indices), gl.STATIC_DRAW);
  gl.bindVertexArray(null);

  gl.bindTexture(gl.TEXTURE_2D, texture);
  gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, model.image);
  // Pixel-art textures: nearest filtering keeps the texels sharp.
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  return { vao, texture, count: file.indices.length };
};

// --- Rigs ---
// Matrices are column-major 4x4, the layout WebGL expects.

export type Mat4 = Float32Array;

const identity = (): Mat4 => new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);

const multiply = (a: Mat4, b: Mat4): Mat4 => {
  const out = new Float32Array(16);
  for (let c = 0; c < 4; c += 1)
    for (let r = 0; r < 4; r += 1)
      out[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
  return out;
};

/** Rotation about `pivot` that tilts up by `pitch`, then turns by `yaw` around the vertical axis. */
const turnAbout = (pivot: [number, number, number], yaw: number, pitch: number): Mat4 => {
  const cy = Math.cos(yaw);
  const sy = Math.sin(yaw);
  const cp = Math.cos(-pitch);
  const sp = Math.sin(-pitch);
  // R = Ry(yaw) * Rx(-pitch)
  const r = [cy, 0, -sy, sy * sp, cp, cy * sp, sy * cp, -sp, cy * cp];
  const [px, py, pz] = pivot;
  return new Float32Array([
    r[0], r[1], r[2], 0,
    r[3], r[4], r[5], 0,
    r[6], r[7], r[8], 0,
    px - (r[0] * px + r[3] * py + r[6] * pz),
    py - (r[1] * px + r[4] * py + r[7] * pz),
    pz - (r[2] * px + r[5] * py + r[8] * pz),
    1,
  ]);
};

const DEG = Math.PI / 180;
// Mascot gaze. The eyes follow the pointer within EYE_YAW and EYE_PITCH. Past
// NECK_FROM radians, the neck takes NECK_SHARE of the remaining angle, up to
// NECK_YAW and NECK_PITCH. The body does not move.
const EYE_YAW = 20 * DEG;
const EYE_PITCH = 12 * DEG;
const NECK_FROM = 0.2;
const NECK_SHARE = 0.55;
const NECK_YAW = 0.3;
const NECK_PITCH = 0.1;

const clamp = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));

/** Damped spring that follows a target value, integrated in steps of at most 8 ms. */
class Spring {
  x = 0;
  private v = 0;
  constructor(private frequency: number, private damping: number) {}
  step(target: number, dt: number) {
    const w = this.frequency * 2 * Math.PI;
    const steps = Math.max(1, Math.ceil(dt / 0.008));
    const h = dt / steps;
    for (let i = 0; i < steps; i += 1) {
      this.v += (-2 * this.damping * w * this.v - w * w * (this.x - target)) * h;
      this.x += this.v * h;
    }
  }
  resting(target: number) {
    return Math.abs(this.x - target) < 0.0006 && Math.abs(this.v) < 0.004;
  }
}

/**
 * Per-frame animation of a model's rigid parts. The mascot's head and eyes
 * follow the pointer; the puzzle cube's layers turn into place after the reveal.
 */
export class Rig {
  private matrices = new Float32Array(16 * MAX_PARTS);
  private neckYaw = new Spring(1.1, 0.72);
  private neckPitch = new Spring(1.1, 0.72);
  private eyeYaw = new Spring(3.4, 0.78);
  private eyePitch = new Spring(3.4, 0.78);
  private index: Record<string, number> = {};

  constructor(private model: StageModel) {
    model.parts.forEach((part, at) => (this.index[part.name] = at));
    for (let i = 0; i < MAX_PARTS; i += 1) this.matrices.set(identity(), i * 16);
  }

  /**
   * Computes the part matrices for this frame. `pointer` ranges from -1 to 1 on
   * each axis, `shown` is true once the model is fully revealed, and `since` is
   * the number of seconds since then. Returns true while any part is moving.
   */
  update(dt: number, pointer: { x: number; y: number } | null, shown: boolean, since: number): boolean {
    const { parts } = this.model;
    const local: Mat4[] = parts.map(() => identity());
    let moving = false;

    if (this.model.name === 'mascot') {
      // The gaze only follows the pointer once the model is fully revealed.
      const yaw = pointer && shown ? Math.atan(pointer.x * 1.5) : 0;
      const pitch = pointer && shown ? Math.atan(-pointer.y * 0.9) : 0;
      const neck = (look: number, limit: number) =>
        Math.sign(look) * Math.min(limit, Math.max(0, Math.abs(look) - NECK_FROM) * NECK_SHARE);
      const want = { neckYaw: neck(yaw, NECK_YAW), neckPitch: neck(pitch, NECK_PITCH), eyeYaw: 0, eyePitch: 0 };
      want.eyeYaw = clamp(yaw - want.neckYaw, -EYE_YAW, EYE_YAW);
      want.eyePitch = clamp(pitch - want.neckPitch, -EYE_PITCH, EYE_PITCH);
      for (const key of ['neckYaw', 'neckPitch', 'eyeYaw', 'eyePitch'] as const) {
        this[key].step(want[key], dt);
        if (!this[key].resting(want[key])) moving = true;
      }
      const head = this.index.head;
      if (head !== undefined) local[head] = turnAbout(parts[head].pivot, this.neckYaw.x, this.neckPitch.x);
      for (const name of ['eye_left', 'eye_right']) {
        const eye = this.index[name];
        if (eye !== undefined) local[eye] = turnAbout(parts[eye].pivot, this.eyeYaw.x, this.eyePitch.x);
      }
    } else if (this.model.name === 'cube') {
      // Until the reveal, the top and bottom layers are held a quarter turn out
      // of place, which leaves the outline unchanged. Once revealed they turn
      // into place, top layer first.
      const settle = (delay: number) => {
        const t = clamp((since - delay) / 0.85, 0, 1);
        if (shown && t < 1) moving = true;
        // Ease-out-back.
        const x = t - 1;
        return shown ? 1 - (1 + 2.25 * x * x * x + 1.25 * x * x) : 1;
      };
      const top = this.index.layer_top;
      const bottom = this.index.layer_bottom;
      if (top !== undefined) local[top] = turnAbout(parts[top].pivot, (Math.PI / 2) * settle(0.15), 0);
      if (bottom !== undefined) local[bottom] = turnAbout(parts[bottom].pivot, (-Math.PI / 2) * settle(0.55), 0);
    }

    // Compose with the parent transform. Parents precede their children in the file.
    const world: Mat4[] = [];
    parts.forEach((part, at) => {
      world[at] = part.parent >= 0 && world[part.parent] ? multiply(world[part.parent], local[at]) : local[at];
      this.matrices.set(world[at], at * 16);
    });
    return moving;
  }

  get data(): Float32Array {
    return this.matrices;
  }
}
