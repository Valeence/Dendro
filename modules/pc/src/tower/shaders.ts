// The look of the tower. Lengths are in millimetres from its upper rear corner, on the side of the
// cables; y goes down. Every pass moves the vertices the same way.

const COMMON = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2DShadow;
uniform vec4 orbit;     // cos(yaw), sin(yaw), horizontal, elevation
uniform vec4 frame;     // half the size of the canvas, pixels per millimetre, shift down
uniform vec4 pivot[7];  // centre of each fan, sin(angle)
uniform vec4 shaft[7];  // its axis, cos(angle)
const vec3 CENTRE = vec3(223., 232., 113.5);
const float REACH = 1. / 241.;

vec3 orient(vec3 p) {
  float depth = dot(p.xz, orbit.yx);
  return vec3(p.x * orbit.x - p.z * orbit.y, p.y * orbit.z + depth * orbit.w, depth * orbit.z - p.y * orbit.w);
}

// A soft light fixed to the camera.
const vec3 LIGHT = vec3(-.408626, -.516159, .752732);
const vec3 ACROSS = vec3(.878853, 0., .477092);
const vec3 DOWN = vec3(-.246255, .856493, .453628);
vec3 lightPoint(vec3 q) {
  return vec3(dot(q, ACROSS) / 1.68, dot(q, DOWN) / 1.68, .5 - dot(q, LIGHT) * .25);
}
`;

const VERTEX = `${COMMON}
layout(location = 0) in ivec4 place;
layout(location = 1) in vec4 direction;
layout(location = 2) in uvec4 ink;

vec3 turn(vec3 p, vec4 axis, float sine) {
  return p * axis.w + cross(axis.xyz, p) * sine + axis.xyz * (dot(axis.xyz, p) * (1. - axis.w));
}

int hitOf() {
  return place.w >> 9;
}

vec3 moved(inout vec3 n) {
  vec3 p = vec3(place.xyz) / 64.;
  if (((place.w >> 4) & 7) > 0) {
    vec4 centre = pivot[hitOf() - 32];
    vec4 axis = shaft[hitOf() - 32];
    p = centre.xyz + turn(p - centre.xyz, axis, centre.w);
    n = turn(n, axis, centre.w);
  }
  return p;
}

vec4 cameraClip(vec3 cam) {
  float w = 1. - cam.z / 4900.;
  vec2 xy = vec2(0., frame.w) * w + cam.xy * frame.z;
  return vec4(xy / vec2(frame.x, -frame.y), 1. - cam.z / 600. - w, w);
}
`;

export const OBJECT_VERTEX = `${VERTEX}
centroid out vec3 pos;
centroid out vec4 normal;
flat out vec3 albedo;
flat out int finish;
flat out int hit;

void main() {
  vec3 n = direction.xyz;
  pos = moved(n);
  gl_Position = cameraClip(orient(pos - CENTRE));
  normal = vec4(orient(n), float(ink.a >> 4) / 15.);
  albedo = vec3(ink.rgb) / 255.;
  finish = int(ink.a & 15u);
  hit = hitOf();
}`;

export const SHADOW_VERTEX = `${VERTEX}
void main() {
  vec3 n = vec3(0.);
  vec3 p = lightPoint(orient(moved(n) - CENTRE) * REACH);
  gl_Position = vec4(p.xy, p.z * 2. - 1., 1.);
}`;

export const SHADOW_FRAGMENT = `#version 300 es
precision mediump float;
void main() {}`;

export const PICK_VERTEX = `${VERTEX}
flat out int hit;
void main() {
  vec3 n = vec3(0.);
  gl_Position = cameraClip(orient(moved(n) - CENTRE));
  hit = hitOf();
}`;

export const PICK_FRAGMENT = `#version 300 es
precision highp float;
precision highp int;
flat in int hit;
out vec4 colour;
void main() {
  colour = vec4(float(hit) / 255., 0., 0., 1.);
}`;

export const OBJECT_FRAGMENT = `${COMMON}
uniform sampler2DShadow lightDepth;
uniform vec2 glow;    // identifier of the lit fan, how much
uniform vec3 reveal;  // height of the scan line, seconds, 1 while it goes down
centroid in vec3 pos;
centroid in vec4 normal;
flat in vec3 albedo;
flat in int finish;
flat in int hit;
out vec4 colour;

const vec2 DISK[12] = vec2[12](
  vec2(-.18, .08), vec2(.32, .08), vec2(.06, -.34), vec2(.06, .41),
  vec2(-.48, -.41), vec2(.62, -.43), vec2(.54, .51), vec2(-.57, .48),
  vec2(-.95, -.13), vec2(.95, .09), vec2(-.17, -.91), vec2(-.11, .96)
);

float saturate(float x) {
  return clamp(x, 0., 1.);
}
float square(float x) {
  return x * x;
}

// The offsets follow the plane of the surface, so that it casts no shadow on itself.
float exposure(vec3 q, vec3 n) {
  float incidence = dot(LIGHT, n);
  if (incidence < .08) return 1.;
  vec3 at = lightPoint(q + n * .0023);
  vec2 slope = vec2(dot(n, ACROSS), dot(n, DOWN)) * (.84 / max(.22, incidence));
  float visibility = 0.;
  for (int i = 0; i < 12; i++) {
    vec2 shift = DISK[i] * .00255;
    visibility += textureLod(lightDepth, vec3(at.xy * .5 + .5 + shift, at.z + dot(slope, shift) - .00042), 0.);
  }
  return mix(1., visibility / 12., smoothstep(.08, .38, incidence));
}

float shine(vec3 axis, vec3 towards, float exponent) {
  return pow(saturate(dot(axis, towards)), exponent);
}

// The holes of a perforated sheet, which blend into their average where they are too small to be seen.
float sheetOpacity(float facing) {
  vec2 uv = ((finish == 8 || finish == 10) ? pos.yz : pos.xz) / (finish == 11 ? 3.55 : 3.85);
  vec2 footprint = fwidth(uv);
  float size = max(footprint.x, footprint.y);
  float edge = max(.012, .43 * size);
  float coverage = smoothstep(.404 - edge, .404 + edge, length(fract(uv) - .5));
  float solid = mix(coverage, .487, smoothstep(.257, .61, size));
  return mix(solid, 1., .5 * (1. - smoothstep(.015, .39, facing)));
}

vec3 bluePulse(vec3 rgb, float strength) {
  return sqrt(clamp(rgb * rgb + vec3(.085, .38, 1.) * strength, 0., 1.));
}

void main() {
  if (reveal.z > 0. && pos.y > reveal.x) discard;
  vec3 n = normalize(normal.xyz);
  vec3 eye = normalize(vec3(0., 0., 4900.) - orient(pos - CENTRE));
  if (dot(n, eye) < 0.) n = -n;
  float facing = saturate(dot(n, eye));
  vec3 r = reflect(-eye, n);
  vec3 base = albedo;
  float contact = saturate(normal.w);
  vec3 q = orient(pos - CENTRE) * REACH;
  float visible = exposure(q, n);
  vec3 key = normalize(vec3(-.84, -1.62, 1.34) - q * .65);
  vec3 right = normalize(vec3(1.71, -.54, 1.26) - q * .74);
  vec3 bounce = normalize(vec3(-.44, 1.63, .88) - q * .71);
  vec3 top = vec3(.92, .97, 1.05);
  vec3 light = vec3(.22 - .071 * n.y)
    + top * ((.21 + .62 * visible) * saturate(dot(key, n)))
    + vec3(1., .93, .84) * (.37 * saturate(dot(right, n)))
    + vec3(.97, .95, 1.) * (.22 * saturate(dot(bounce, n)));
  bool metal = finish == 1 || finish == 2 || finish == 13;
  float polish = finish == 1 ? .88 : finish == 13 ? .77 : finish == 2 ? .43 : .15;
  float lobe = shine(r, key, finish == 1 ? 34. : 16.) + .51 * shine(r, right, 37.) + .32 * shine(r, bounce, 24.);

  // The reflection of four soft boxes, which changes across a large flat side.
  vec3 wall = q + r * 1.56;
  vec3 window = q + r * 1.15;
  vec3 ceiling = q + r * 1.25;
  float side = exp(-square((wall.x + 1.12 - .12 * wall.y) * 1.7) - square((wall.y + .19) * .81));
  float rail = exp(-square((window.x - 1.08 + .36 * window.y) * 2.5) - square((window.y - .35) * .97));
  float overhead = exp(-square((ceiling.y + 1.29 - .18 * ceiling.x) * 2.52) - square((ceiling.x + .2) * .75));
  float strip = exp(-square((ceiling.y - 1.09 - .12 * ceiling.x) * 3.2) - square((ceiling.x - .59) * 1.45));
  float rim = pow(1. - facing, 3.);
  vec3 gloss = top * ((.039 + .078 * polish) * lobe + .021 * rim);
  gloss += top * (.104 * side + .237 * overhead + .177 * rail + .279 * strip)
    * polish * (.4 + .6 * saturate(.6 + r.z));
  if (metal) {
    light *= .84 + .26 * saturate(-r.y) + .07 * saturate(.6 - q.x);
    gloss += vec3(.018, .017, .016) * polish * saturate(.56 + .54 * r.x - .24 * r.y);
  }
  if (finish == 2 || (finish >= 8 && finish <= 11)) {
    float tilt = saturate(-n.y * .88 + facing * .16);
    float sky = exp(-square((q.x + .12 + r.x * .56) * 1.28));
    float below = exp(-square((q.x + r.x * .41 - .77) * 2.) - square((q.y + r.y * .36 - .95) * 3.2));
    gloss += top * (.091 * sky * tilt * tilt + .096 * below * saturate(.6 + facing));
    gloss += vec3(.013, .015, .017) * (.6 + .4 * q.x) * saturate(-r.y);
  }
  if (finish == 13) {
    gloss *= vec3(1., .92, .74);
    float sweep = dot(q.xy, vec2(.8, .34)) + r.x * .62;
    light *= .89 + .31 * exp(-sweep * sweep * 3.1) + .09 * saturate(.66 + q.x);
  }
  if (finish == 7) {
    float thread = dot(pos, vec3(.82, .61, .79)) * .66;
    float fade = 1. - smoothstep(.07, .55, fwidth(thread));
    base *= 1. + .23 * fade * .5 * cos(thread * 6.283185);
    gloss *= .31;
  }
  if (finish == 3) gloss += .11 * top * smoothstep(.08, .2, -r.y) * saturate(1. - r.x);
  // Inside, the light comes from the glass and from both perforated sides.
  if (finish != 6) {
    float inner = saturate((pos.x - 10.) / 30.) * saturate((438. - pos.x) / 35.)
      * saturate((pos.y - 4.) / 37.) * saturate((439. - pos.y) / 29.)
      * saturate((220. - pos.z) / 32.) * saturate((pos.z - 4.) / 25.);
    vec3 away = (pos - vec3(132., 135., 89.)) / 66.;
    light *= 1. - inner * .21;
    if (hit >= 32 && hit <= 35) {
      light += .21;
      gloss += top * .0026;
    }
    gloss *= 1. - inner * .32;
    gloss += vec3(.004, .012, .014) * exp(-dot(away, away));
  }
  if (finish == 7) gloss += top * (.004 + .028 * shine(r, right, 9.) + .012 * rim);
  gloss *= .58 + .42 * visible;
  light *= .82 + .18 * visible;
  vec3 rgb = sqrt(max(vec3(0.), base * base * light + gloss)) * (.034 + .966 * contact);
  if (finish == 4) rgb = base;
  if (finish == 5) rgb = base * (.81 + .19 * facing) * (.78 + .22 * visible);
  if (finish == 6) rgb = mix(base, vec3(1.), .15);
  if (glow.y > 0. && hit == int(glow.x)) {
    int slot = hit - 32;
    float radius = length(cross(pos - pivot[slot].xyz, shaft[slot].xyz));
    float ring = 1. - smoothstep(.75, 2.4, abs(radius - (slot < 2 ? 67. : slot == 6 ? 33. : 56.5)));
    rgb = mix(rgb, vec3(.24, .545, 1.), glow.y * (.07 + .75 * ring));
  }
  if (reveal.z > 0.) {
    float above = reveal.x - pos.y;
    float edge = 1. - smoothstep(0., 7.3, above);
    float fresh = 1. - smoothstep(0., 71., above);
    float lines = smoothstep(.42, .58, fract(-pos.y / 8.8 - reveal.y * 2.4));
    rgb = bluePulse(rgb, (1.5 * edge + .4 * fresh * lines) * (1. - smoothstep(451., 484., reveal.x)));
  }
  colour = vec4(clamp(rgb, 0., 1.), finish >= 8 && finish <= 11 ? sheetOpacity(facing) : 1.);
}`;
