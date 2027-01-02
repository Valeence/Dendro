// The tower in 3D, drawn with WebGL2. Its fans turn with their real speed, and each of its parts can
// be pointed at. Nothing is drawn while nothing moves.
//
// `tower.mesh` holds little-endian numbers: `D3P2`, then how many vertices, indices of solid parts
// and indices of perforated sheets there are, then the three lists. A vertex takes 16 bytes: its
// position in 1/64 mm, its flags (`part + 16 * turns + 512 * identifier`), its normal, its colour
// and, in a last byte, its finish and how open its surroundings are.
import { clamp, prefersReducedMotion } from '@dendro/lib/util';
import {
  OBJECT_FRAGMENT,
  OBJECT_VERTEX,
  PICK_FRAGMENT,
  PICK_VERTEX,
  SHADOW_FRAGMENT,
  SHADOW_VERTEX,
} from './shaders';
import meshUrl from './tower.mesh?url';

type Point = [number, number, number];

/** The identifier of the first fan. The others follow, and the pump is the last. */
const FAN = 32;
export const PUMP_PLACE = 6;
const D = Math.SQRT1_2;
/** Where each fan turns, around which axis, and its radius. */
const FANS: { centre: Point; axis: Point; radius: number }[] = [
  { centre: [413.5, 103, 114], axis: [1, 0, 0], radius: 70 },
  { centre: [413.5, 249, 114], axis: [1, 0, 0], radius: 70 },
  { centre: [341, 377, 114], axis: [D, D, 0], radius: 60 },
  { centre: [32.5, 124, 136], axis: [1, 0, 0], radius: 60 },
  { centre: [219, 45.5, 119], axis: [0, 1, 0], radius: 60 },
  { centre: [99, 45.5, 119], axis: [0, 1, 0], radius: 60 },
  { centre: [132, 135, 91], axis: [1, 0, 0], radius: 0 },
];
export const PLACES = FANS.length;

/** The other parts that have something to say. */
export type TowerPart = 'cpu' | 'gpu' | 'memory' | 'drive';
const PARTS: Record<TowerPart, { hit: number; centre: Point }> = {
  gpu: { hit: 2, centre: [150, 286, 150] },
  memory: { hit: 4, centre: [204, 135, 74] },
  // The cooler of the processor.
  cpu: { hit: 5, centre: [159, 38, 185] },
  drive: { hit: 20, centre: [129, 200, 42] },
};
/** A place of a fan, or another part. */
export type Target = number | TowerPart;
export const TARGETS: Target[] = [...FANS.keys(), ...(Object.keys(PARTS) as TowerPart[])];

const targetOf = (hit: number): Target | null => {
  if (hit >= FAN && hit < FAN + PLACES) return hit - FAN;
  return (Object.keys(PARTS) as TowerPart[]).find((part) => PARTS[part].hit === hit) ?? null;
};

const CENTRE: Point = [223, 232, 113.5];
const SHADOW_SIZE = 1792;
const VERTEX_BYTES = 16;
/** Rows of millimetres the scan line goes through, and how long it takes. */
const SCAN = { from: -12, to: 484, seconds: 1.25 };
const radians = (degrees: number) => (degrees * Math.PI) / 180;
const REST = { yaw: 30, pitch: 17, zoom: 1 };

let file: Promise<ArrayBuffer> | null = null;
/** Kept, because the page comes and goes. */
const loadMesh = () => {
  file ??= fetch(meshUrl)
    .then((answer) => {
      if (!answer.ok) throw Error(`${meshUrl}: ${answer.status}`);
      return answer.arrayBuffer();
    })
    .catch((error) => {
      file = null;
      throw error;
    });
  return file;
};

/** A disc over each fan, so that the gaps between its blades can be clicked as well. */
const discs = () => {
  const STEPS = 24;
  const data = new DataView(new ArrayBuffer(FANS.length * STEPS * 3 * VERTEX_BYTES));
  let at = 0;
  FANS.forEach(({ centre, axis, radius }, place) => {
    // Two directions across the axis.
    const u: Point = [-axis[1], axis[0], 0];
    const corner = (step: number, r: number) => {
      const angle = (step / STEPS) * 2 * Math.PI;
      const [a, b] = [Math.cos(angle) * r, Math.sin(angle) * r];
      [centre[0] + u[0] * a, centre[1] + u[1] * a, centre[2] + b].forEach((value, i) =>
        data.setInt16(at + i * 2, Math.round(value * 64), true),
      );
      data.setInt16(at + 6, (FAN + place) * 512, true);
      at += VERTEX_BYTES;
    };
    for (let step = 0; step < STEPS; step += 1) {
      corner(0, 0);
      corner(step, radius);
      corner(step + 1, radius);
    }
  });
  return { data, count: FANS.length * STEPS * 3 };
};

interface Program {
  program: WebGLProgram;
  at: (name: string) => WebGLUniformLocation | null;
}

export class TowerScene {
  /** How hard each fan works, in percent, or `null` while it is not known. */
  duties: (number | null)[] = FANS.map(() => null);
  /** Called after each drawing, to move what is written over the tower. */
  onDraw: () => void = () => undefined;

  private gl: WebGL2RenderingContext;
  private object: Program;
  private shadow: Program;
  private pick: Program;
  private mesh: WebGLVertexArrayObject | null = null;
  private solid = 0;
  private sheets = 0;
  private discs: WebGLVertexArrayObject | null = null;
  private discCount = 0;
  private shadowTarget: WebGLFramebuffer;
  private pickTarget: WebGLFramebuffer;
  private pickBuffers: WebGLRenderbuffer[];
  private pickSize = '';

  private view = { ...REST };
  private wanted = { ...REST };
  private angles = FANS.map((_, index) => index * 0.7);
  private speeds = FANS.map(() => 0);
  private lit: number | null = null;
  private glow = 0;
  private glowing = 0;
  private scan = prefersReducedMotion() ? 1 : 0;
  private width = 1;
  private height = 1;
  private raf = 0;
  private before = 0;
  private running = false;
  private disposed = false;
  private watcher: ResizeObserver;

  constructor(private canvas: HTMLCanvasElement) {
    const gl = canvas.getContext('webgl2', { antialias: true, alpha: true, powerPreference: 'high-performance' });
    if (!gl) throw Error('WebGL2');
    this.gl = gl;
    // All are asked for before any is waited for, so that the driver prepares them together.
    this.object = this.build(OBJECT_VERTEX, OBJECT_FRAGMENT);
    this.shadow = this.build(SHADOW_VERTEX, SHADOW_FRAGMENT);
    this.pick = this.build(PICK_VERTEX, PICK_FRAGMENT);

    const depth = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, depth);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, SHADOW_SIZE, SHADOW_SIZE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    this.shadowTarget = gl.createFramebuffer()!;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.shadowTarget);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, depth, 0);

    this.pickTarget = gl.createFramebuffer()!;
    this.pickBuffers = [gl.createRenderbuffer()!, gl.createRenderbuffer()!];
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.pickTarget);
    [gl.COLOR_ATTACHMENT0, gl.DEPTH_ATTACHMENT].forEach((point, i) => {
      gl.bindRenderbuffer(gl.RENDERBUFFER, this.pickBuffers[i]);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, point, gl.RENDERBUFFER, this.pickBuffers[i]);
    });
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);

    this.watcher = new ResizeObserver(() => this.wake());
    this.watcher.observe(canvas);
  }

  /** Rejects when the tower cannot be shown. */
  async load() {
    const file = await loadMesh();
    await this.compiled();
    if (this.disposed) return;
    const [vertices, solid, sheets] = new Uint32Array(file, 4, 3);
    const indices = 16 + vertices * VERTEX_BYTES;
    this.mesh = this.upload(new Uint8Array(file, 16, vertices * VERTEX_BYTES));
    this.gl.bindBuffer(this.gl.ELEMENT_ARRAY_BUFFER, this.gl.createBuffer());
    this.gl.bufferData(
      this.gl.ELEMENT_ARRAY_BUFFER,
      new Uint32Array(file, indices, solid + sheets),
      this.gl.STATIC_DRAW,
    );
    [this.solid, this.sheets] = [solid, sheets];
    const { data, count } = discs();
    this.discs = this.upload(data);
    this.discCount = count;
    this.gl.bindVertexArray(null);
    this.wake();
  }

  /** Whether it may move. It stops by itself when nothing does. */
  run(running: boolean) {
    this.running = running;
    this.wake();
  }

  light(place: number | null) {
    if (place !== null) this.lit = place;
    this.glowing = place === null ? 0 : 1;
    this.wake();
  }

  turn(x: number, y: number) {
    this.wanted.yaw -= x * 0.4;
    this.wanted.pitch = clamp(this.wanted.pitch + y * 0.3, -60, 80);
    this.wake();
  }

  zoom(by: number) {
    this.wanted.zoom = clamp(this.wanted.zoom * by, 0.7, 3);
    this.wake();
  }

  /** Back to how it was, by the shortest way. */
  home() {
    this.view.yaw -= 360 * Math.round((this.view.yaw - REST.yaw) / 360);
    this.wanted = { ...REST };
    this.wake();
  }

  wake() {
    if (this.disposed || !this.running || !this.mesh || this.raf) return;
    this.before = 0;
    this.raf = requestAnimationFrame(this.step);
  }

  /** What is under this point of the canvas. */
  at(x: number, y: number): Target | null {
    const { gl } = this;
    if (!this.mesh || this.scan < 1 || gl.isContextLost()) return null;
    const [width, height] = [Math.round(this.width), Math.round(this.height)];
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.pickTarget);
    if (this.pickSize !== `${width} ${height}`) {
      this.pickSize = `${width} ${height}`;
      [gl.RGBA8, gl.DEPTH_COMPONENT24].forEach((format, i) => {
        gl.bindRenderbuffer(gl.RENDERBUFFER, this.pickBuffers[i]);
        gl.renderbufferStorage(gl.RENDERBUFFER, format, width, height);
      });
    }
    gl.viewport(0, 0, width, height);
    gl.enable(gl.SCISSOR_TEST);
    const [column, row] = [Math.floor(x), height - 1 - Math.floor(y)];
    gl.scissor(column, row, 1, 1);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    this.use(this.pick);
    gl.bindVertexArray(this.mesh);
    gl.drawElements(gl.TRIANGLES, this.solid, gl.UNSIGNED_INT, 0);
    gl.bindVertexArray(this.discs);
    gl.drawArrays(gl.TRIANGLES, 0, this.discCount);
    const pixel = new Uint8Array(4);
    gl.readPixels(column, row, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
    gl.disable(gl.SCISSOR_TEST);
    gl.bindVertexArray(null);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return targetOf(pixel[0]);
  }

  /** Where the middle of a part is on the canvas. */
  place(target: Target): [number, number] {
    const { centre } = typeof target === 'number' ? FANS[target] : PARTS[target];
    const [cos, sin, horizontal, elevation] = this.orbit();
    const [x, y, z] = centre.map((value, i) => value - CENTRE[i]);
    const depth = x * sin + z * cos;
    const w = 1 - (depth * horizontal - y * elevation) / 4900;
    const { scale, shift } = this.framing();
    return [
      this.width / 2 + ((x * cos - z * sin) * scale) / w,
      this.height / 2 + shift + ((y * horizontal + depth * elevation) * scale) / w,
    ];
  }

  dispose() {
    this.disposed = true;
    cancelAnimationFrame(this.raf);
    this.watcher.disconnect();
    this.gl.getExtension('WEBGL_lose_context')?.loseContext();
  }

  private build(vertex: string, fragment: string): Program {
    const { gl } = this;
    const program = gl.createProgram()!;
    [vertex, fragment].forEach((source, i) => {
      const shader = gl.createShader(i ? gl.FRAGMENT_SHADER : gl.VERTEX_SHADER)!;
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    });
    gl.linkProgram(program);
    const known = new Map<string, WebGLUniformLocation | null>();
    const at = (name: string) => {
      if (!known.has(name)) known.set(name, gl.getUniformLocation(program, name));
      return known.get(name) ?? null;
    };
    return { program, at };
  }

  /** Waits for the shaders without holding the page, where the driver allows it. */
  private async compiled() {
    const { gl } = this;
    const programs = [this.object, this.shadow, this.pick].map(({ program }) => program);
    const parallel = gl.getExtension('KHR_parallel_shader_compile');
    while (
      parallel &&
      !this.disposed &&
      !gl.isContextLost() &&
      !programs.every((program) => gl.getProgramParameter(program, parallel.COMPLETION_STATUS_KHR))
    ) {
      await new Promise((done) => setTimeout(done, 16));
    }
    if (this.disposed) return;
    for (const program of programs) {
      if (gl.getProgramParameter(program, gl.LINK_STATUS)) continue;
      const shaders = gl.getAttachedShaders(program) ?? [];
      const logs = [...shaders.map((shader) => gl.getShaderInfoLog(shader)), gl.getProgramInfoLog(program)];
      throw Error(logs.filter(Boolean).join('\n') || 'WebGL2');
    }
  }

  private upload(vertices: AllowSharedBufferSource) {
    const { gl } = this;
    const array = gl.createVertexArray();
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, vertices, gl.STATIC_DRAW);
    gl.vertexAttribIPointer(0, 4, gl.SHORT, VERTEX_BYTES, 0);
    gl.vertexAttribPointer(1, 4, gl.BYTE, true, VERTEX_BYTES, 8);
    gl.vertexAttribIPointer(2, 4, gl.UNSIGNED_BYTE, VERTEX_BYTES, 12);
    [0, 1, 2].forEach((index) => gl.enableVertexAttribArray(index));
    return array;
  }

  private orbit(): [number, number, number, number] {
    const [yaw, pitch] = [radians(this.view.yaw), radians(this.view.pitch)];
    const [cos, sin] = [Math.cos(yaw), Math.sin(yaw)];
    // Close to an ordinary rotation, as the tower was drawn for its resting view.
    const horizontal = (Math.cos(pitch) / Math.cos(radians(REST.pitch))) * 0.956;
    const elevation = (Math.sin(pitch) / Math.sin(radians(REST.pitch))) * 0.292;
    return [cos, sin, horizontal, elevation];
  }

  private framing() {
    const unit = Math.min(this.width / 440, this.height / 392);
    return { scale: this.view.zoom * 0.625 * unit, shift: 5 * unit };
  }

  private use({ program, at }: Program) {
    const { gl } = this;
    const { scale, shift } = this.framing();
    gl.useProgram(program);
    gl.uniform4f(at('orbit'), ...this.orbit());
    gl.uniform4f(at('frame'), this.width / 2, this.height / 2, scale, shift);
    gl.uniform4fv(at('pivot'), FANS.flatMap(({ centre }, i) => [...centre, Math.sin(this.angles[i])]));
    gl.uniform4fv(at('shaft'), FANS.flatMap(({ axis }, i) => [...axis, Math.cos(this.angles[i])]));
  }

  private step = (now: number) => {
    this.raf = 0;
    if (this.disposed || !this.running || this.gl.isContextLost()) return;
    const elapsed = this.before ? now - this.before : 16;
    const settled = this.scan >= 1 && !this.moves();
    // Blades alone do not need more than 60 images per second.
    if (settled && elapsed < 14) {
      this.raf = requestAnimationFrame(this.step);
      return;
    }
    this.before = now;
    const time = Math.min(elapsed, 100) / 1000;
    const near = (rate: number) => 1 - Math.exp(-time * rate);
    const still = prefersReducedMotion();
    (['yaw', 'pitch', 'zoom'] as const).forEach((key) => {
      const gap = this.wanted[key] - this.view[key];
      const end = still || Math.abs(gap) < (key === 'zoom' ? 0.0005 : 0.02);
      this.view[key] = end ? this.wanted[key] : this.view[key] + gap * near(key === 'zoom' ? 12 : 16);
    });
    const gap = this.glowing - this.glow;
    this.glow = still || Math.abs(gap) < 0.01 ? this.glowing : this.glow + gap * near(14);
    this.scan = Math.min(1, this.scan + time / SCAN.seconds);
    this.speeds = this.speeds.map((speed, i) => {
      const duty = this.duties[i];
      const wanted = duty === null || duty <= 0 || still ? 0 : 0.32 + duty * 0.022;
      const next = speed + (wanted - speed) * near(2);
      return wanted === 0 && next < 0.02 ? 0 : next;
    });
    this.angles = this.angles.map((angle, i) => (angle + time * this.speeds[i]) % (2 * Math.PI));
    this.draw(now / 1000);
    this.onDraw();
    if (this.scan < 1 || this.moves() || this.speeds.some((speed) => speed > 0)) {
      this.raf = requestAnimationFrame(this.step);
    }
  };

  private moves() {
    const { view, wanted } = this;
    return (
      view.yaw !== wanted.yaw || view.pitch !== wanted.pitch || view.zoom !== wanted.zoom || this.glow !== this.glowing
    );
  }

  private draw(seconds: number) {
    const { gl, canvas } = this;
    this.width = canvas.clientWidth || 1;
    this.height = canvas.clientHeight || 1;
    const density = Math.min(2, window.devicePixelRatio || 1);
    const [width, height] = [Math.round(this.width * density), Math.round(this.height * density)];
    if (canvas.width !== width || canvas.height !== height) [canvas.width, canvas.height] = [width, height];

    gl.enable(gl.DEPTH_TEST);
    gl.bindVertexArray(this.mesh);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.shadowTarget);
    gl.viewport(0, 0, SHADOW_SIZE, SHADOW_SIZE);
    gl.clear(gl.DEPTH_BUFFER_BIT);
    this.use(this.shadow);
    gl.drawElements(gl.TRIANGLES, this.solid, gl.UNSIGNED_INT, 0);

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, width, height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    this.use(this.object);
    const { at } = this.object;
    const eased = this.scan < 0.5 ? 2 * this.scan ** 2 : 1 - (-2 * this.scan + 2) ** 2 / 2;
    gl.uniform3f(at('reveal'), SCAN.from + (SCAN.to - SCAN.from) * eased, seconds % 60, this.scan < 1 ? 1 : 0);
    gl.uniform2f(at('glow'), FAN + (this.lit ?? 0), this.lit === null ? 0 : this.glow);
    gl.drawElements(gl.TRIANGLES, this.solid, gl.UNSIGNED_INT, 0);
    // The perforated sheets, over what they let through.
    gl.enable(gl.BLEND);
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.depthMask(false);
    gl.drawElements(gl.TRIANGLES, this.sheets, gl.UNSIGNED_INT, this.solid * 4);
    gl.depthMask(true);
    gl.disable(gl.BLEND);
    gl.bindVertexArray(null);
  }
}
