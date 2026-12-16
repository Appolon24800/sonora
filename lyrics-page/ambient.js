/* Sonora's ambient background, ported from the app's `waves.wgsl`.
   Five soft pools of colour drift over a stage, shaded down so lyrics stay
   readable on top. The colours come from the same algorithm the app runs on
   a cover's palette (`Ambient::colors`), here for a made-up sleeve for the
   sample song. */
(() => {
  "use strict";

  // The hues a cover would hand the field: a warm lantern amber and its
  // runner-up, a rose red.
  const TINT = { h: 0.075, s: 0.6, l: 0.5 };
  const SECOND = { h: 0.97, s: 0.55, l: 0.45 };
  // Theme::dark()'s page colour, which the stage is cut from.
  const PAGE = [11 / 255, 11 / 255, 11 / 255];
  // How much of itself the field keeps under the dark overlay that holds
  // lyrics readable over it.
  const SHADE = 0.55;

  const canvas = document.getElementById("ambient");
  const gl = canvas.getContext("webgl2", {
    antialias: false,
    alpha: false,
    depth: false,
    stencil: false,
    powerPreference: "low-power",
  });

  if (!gl) {
    // No WebGL: a still wash in the same family stands in for the field.
    canvas.style.background =
      "radial-gradient(120% 90% at 30% 20%, #2a1c10 0%, #140d08 45%, #0b0b0b 100%)";
    return;
  }

  const VERTEX = `#version 300 es
void main() {
  vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}`;

  const FRAGMENT = `#version 300 es
precision highp float;

uniform vec2 uSize;
uniform float uTime;
uniform vec3 uColors[5];
uniform vec3 uStage;

out vec4 fragColor;

const float PEAK = 0.72;
const float DENSITY = 3.0;
const float SOFTNESS = 2.2;
const float VIGNETTE = 0.6;
const float CEILING = 0.18;

float cellHash(vec2 cell) {
  vec2 p = fract(cell * vec2(0.1618034, 0.2718282));
  p += dot(p, p.yx + vec2(41.31, 17.47));
  return fract(p.x * p.y * 95.4307);
}

vec2 quintic(vec2 t) {
  return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

float gradient(vec2 cell, vec2 offset) {
  uint h = uint(cellHash(cell) * 16.0);
  float x = ((h & 1u) != 0u) ? 1.0 : -1.0;
  float y = ((h & 2u) != 0u) ? 1.0 : -1.0;
  vec2 axis = ((h & 8u) != 0u) ? vec2(0.0, y) : vec2(x, 0.0);
  vec2 g = ((h & 4u) != 0u) ? vec2(x, y) * 0.70710678 : axis;
  return dot(g, offset);
}

float gradientNoise(vec2 p) {
  vec2 cell = floor(p);
  vec2 local = fract(p);
  vec2 f = quintic(local);
  float a = gradient(cell, local);
  float b = gradient(cell + vec2(1.0, 0.0), local - vec2(1.0, 0.0));
  float c = gradient(cell + vec2(0.0, 1.0), local - vec2(0.0, 1.0));
  float d = gradient(cell + vec2(1.0, 1.0), local - vec2(1.0, 1.0));
  return mix(mix(a, b, f.x), mix(c, d, f.x), f.y) * 1.4142;
}

vec2 rotate(vec2 v, float angle) {
  float c = cos(angle);
  float s = sin(angle);
  return vec2(c * v.x + s * v.y, c * v.y - s * v.x);
}

float pool(vec2 q, float scale, vec2 seed, vec2 drift, float soft) {
  float reach = 0.4 * soft;
  return smoothstep(0.2 - reach, 0.2 + reach, gradientNoise(q * scale + seed + drift));
}

float interleavedNoise(vec2 fragCoord) {
  return fract(52.9829189 * fract(dot(floor(fragCoord), vec2(0.06711056, 0.00583715))));
}

vec3 dither(vec3 rgb, vec2 fragCoord) {
  float a = interleavedNoise(fragCoord);
  float b = interleavedNoise(fragCoord + vec2(113.0, 71.0));
  return rgb + vec3((a + b - 1.0) / 255.0);
}

void main() {
  vec2 frag = gl_FragCoord.xy;
  vec2 position = vec2(frag.x, uSize.y - frag.y);
  vec2 uv = position / uSize;
  float t = uTime;

  vec2 p = (position - uSize * 0.5) / max(sqrt(uSize.x * uSize.y), 1.0) * DENSITY;

  vec2 pivot = vec2(0.23 + 0.3 * sin(t * 0.031), -0.17 + 0.25 * cos(t * 0.023));
  float turn = 1.2 * gradientNoise(p * 0.55 + vec2(t * 0.045, 3.1));
  vec2 q = rotate(p - pivot, turn) + pivot;
  q += 0.26 * vec2(
    gradientNoise(q * 1.05 + vec2(0.0, t * 0.06)),
    gradientNoise(q * 1.05 + vec2(5.2, -t * 0.05))
  );
  q.x += 0.07 * sin(q.y * 2.2 + t * 0.21);
  q.y += 0.06 * sin(q.x * 2.9 - t * 0.17);

  vec3 color = uStage;
  color = mix(color, uColors[0], PEAK * pool(q, 1.1, vec2(1.3, 0.0), vec2(t * 0.05, 0.0), SOFTNESS));
  color = mix(color, uColors[1], PEAK * pool(q, 1.3, vec2(-4.7, 2.2), vec2(0.0, -t * 0.055), SOFTNESS));
  color = mix(color, uColors[2], PEAK * pool(q, 1.0, vec2(7.1, -3.4), vec2(-t * 0.045, 0.0), SOFTNESS));
  color = mix(color, uColors[3], PEAK * pool(q, 1.2, vec2(-2.6, -6.3), vec2(0.0, t * 0.04), SOFTNESS));
  color = mix(color, uColors[4], PEAK * pool(q, 1.15, vec2(9.4, 5.8), vec2(t * 0.035, -t * 0.03), SOFTNESS));

  float edge = length((uv - vec2(0.5)) * 2.0) * 0.7071;
  color *= 1.0 - VIGNETTE * smoothstep(0.15, 1.0, edge);

  float level = dot(color, vec3(0.2126, 0.7152, 0.0722));
  if (level > CEILING) {
    color *= (CEILING + (level - CEILING) * 0.35) / level;
  }

  fragColor = vec4(dither(color, frag), 1.0);
}`;

  let program;
  try {
    const compile = (type, source) => {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
        throw new Error(gl.getShaderInfoLog(shader) || "shader failed");
      }
      return shader;
    };

    program = gl.createProgram();
    gl.attachShader(program, compile(gl.VERTEX_SHADER, VERTEX));
    gl.attachShader(program, compile(gl.FRAGMENT_SHADER, FRAGMENT));
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      throw new Error(gl.getProgramInfoLog(program) || "program failed");
    }
  } catch (error) {
    console.warn("ambient:", error);
    canvas.style.background =
      "radial-gradient(120% 90% at 30% 20%, #2a1c10 0%, #140d08 45%, #0b0b0b 100%)";
    return;
  }
  gl.useProgram(program);

  const vertex = gl.createVertexArray();
  gl.bindVertexArray(vertex);

  const uSize = gl.getUniformLocation(program, "uSize");
  const uTime = gl.getUniformLocation(program, "uTime");
  const uColors = gl.getUniformLocation(program, "uColors");
  const uStage = gl.getUniformLocation(program, "uStage");

  const clamp = (value, least, most) => Math.min(Math.max(value, least), most);

  // Hsla to sRGB channels, as gpui reads a colour.
  const hsl = (h, s, l) => {
    const k = (n) => (n + h * 12) % 12;
    const a = s * Math.min(l, 1 - l);
    const channel = (n) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
    return [channel(0), channel(8), channel(4)];
  };

  // Ambient::colors, cut by the dark overlay the way `shaded` does it.
  const fieldColors = () => {
    const accent = {
      h: TINT.h,
      s: clamp(TINT.s, 0.6, 0.85),
      l: 0.44,
    };
    const base = {
      h: accent.h,
      s: clamp(accent.s * 0.9 + 0.04, 0.45, 0.75),
      l: clamp(0.4 + (accent.l - 0.45) * 0.5, 0.28, 0.52),
    };
    const second = {
      h: SECOND.h,
      s: clamp(SECOND.s * 0.9, 0.4, 0.72),
      l: clamp(0.38 + (SECOND.l - 0.45) * 0.5, 0.28, 0.5),
    };
    const colors = [
      base,
      { h: base.h, s: clamp(base.s - 0.08, 0.4, 0.75), l: clamp(base.l + 0.14, 0.3, 0.62) },
      second,
      { h: base.h, s: clamp(base.s + 0.04, 0.45, 0.8), l: clamp(base.l - 0.13, 0.18, 0.45) },
      { h: (base.h + 0.97) % 1, s: clamp(base.s - 0.02, 0.4, 0.78), l: clamp(base.l - 0.16, 0.16, 0.4) },
    ];
    // The order the field lays them down: base, highlight, shadow, deep, runner-up.
    const layered = [colors[0], colors[1], colors[3], colors[4], colors[2]];
    const kept = 1 - SHADE;
    return layered.map((color) => hsl(color.h, color.s, color.l).map((channel) => channel * kept));
  };

  const colors = fieldColors().flat();
  const stage = PAGE.map((channel) => channel * (1 - SHADE));

  gl.uniform3fv(uColors, colors);
  gl.uniform3fv(uStage, stage);

  const resize = () => {
    const dpr = window.devicePixelRatio || 1;
    const width = Math.max(1, Math.ceil((canvas.clientWidth * dpr) / 4));
    const height = Math.max(1, Math.ceil((canvas.clientHeight * dpr) / 4));
    if (canvas.width === width && canvas.height === height) {
      return;
    }
    canvas.width = width;
    canvas.height = height;
    gl.viewport(0, 0, width, height);
    // The field is drawn at a quarter of the window's side and stretched
    // back over it, as the app does: nothing in it is sharper than a blur.
    // The shader takes its size and position in the same pixels, so the
    // pattern is the same at any resolution.
    gl.uniform2f(uSize, width, height);
  };

  window.addEventListener("resize", resize);
  resize();

  // One frame up front so the field is there before the sheet's script runs.
  gl.uniform1f(uTime, 0);
  gl.drawArrays(gl.TRIANGLES, 0, 3);

  window.Ambient = {
    draw(time) {
      gl.uniform1f(uTime, time);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
  };
})();
