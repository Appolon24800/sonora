/* Sonora - Now playing, rebuilt for the web.

   Layout numbers come from the app's theme and metrics; motion comes from
   its own curves: springs stepped with gpui's analytic propagator, spans
   from `ui::Motion`, and the lyrics' karaoke maths (pace, reveal, rise,
   glow, swell) ported from `crates/views/src/chrome/aside.rs`. */
(() => {
  "use strict";

  // ---------- the app's constants ----------

  const BASE_TEXT = 14;
  const REM = 16;
  const LEADING = 1.25;

  // ui::Motion, at the default pace.
  const CONTROL = 0.11;
  const QUICK = 0.12;
  const BASE = 0.2;
  // How long a hover highlight takes to fade out.
  const DIM = 0.1;

  // The lyrics sheet.
  const PIN = 0.25;
  const ACTIVE_VERSE_GROWTH = 2;
  const FULLSCREEN_VERSE_GROWTH = 3;
  const VERSE_GAP = 0.6;
  const VERSE_PADDING = 0.15;
  const VERSE_SIDE_PADDING = 0.45;
  const VERSE_FADE = 1.25;
  const PAST = 0.4;
  const AHEAD = 0.6;
  const QUIET = 0.56;
  const BLUR = 0.13;
  const HAZE = 0.45;
  const VEIL = 0.3;
  const HAZE_STEP = 0.25;
  const HAZE_LEAST = 0.3;
  const REVEAL = 1.2;
  const PRESSED = 0.955;
  const SIZE_STEP = 0.125;
  const LYRICS_FRAME = { width: 1152, height: 648 };
  const LYRICS_FRAME_MOST = 2;

  // Karaoke.
  const PACE_HEADROOM = 2;
  const PACE_LEAST = 10;
  const PACE_LAG = 0.4;
  const LETTER_RISE = 0.07;
  const RISE_LEAST = 1.1;
  const RISE_STEP = 0.125;
  const GLOW_SHORT = 0.6;
  const GLOW_LONG = 1.2;
  const GLOW = 0.25;
  const GLOW_BLUR = 0.14;
  const GLOW_BLUR_LEAST = 4;
  const GLOW_LONGEST = 2.2;
  const GLOW_MOST = 0.35;
  const GLOW_SEE = 0.12;
  const GLOW_FADE = 0.4;
  const SWELL_SHORT = 1.5;
  const SWELL_LONG = 2.5;
  const SWELL = 0.1;
  const SWELL_ROOM = 0.1;
  const BASELINE = 0.35;
  const SWELL_SETTLE = 0.7;
  const SWELL_GROW = 0.5;
  const SWELL_SPREAD = 0.35;
  const SWELL_WAVE = 0.15;
  const SLICE_BLEED = 0.5;
  const INSTRUMENTAL_BREAK = 5;
  const SETTLE = 4;

  // Row lag while the sheet scrolls itself.
  const LAG = 24;
  const LAG_SHARE = 0.28;
  const LAG_TRAIL = 0.9;
  const LAG_STAGGER = 0.35;
  const LAG_LEAST = 0.05;
  const LAG_STALL = 0.064;

  const clamp = (value, least, most) => Math.min(Math.max(value, least), most);

  // A cubic bezier timing curve, solved the way ui::motion does.
  const cubicBezier = (progress, x1, y1, x2, y2) => {
    if (progress === 0 || progress === 1) return progress;
    const axis = (t, a, b) => {
      const remaining = 1 - t;
      return 3 * remaining * remaining * t * a + 3 * remaining * t * t * b + t * t * t;
    };
    const slope = (t) => {
      const remaining = 1 - t;
      return 3 * remaining * remaining * x1 + 6 * remaining * t * (x2 - x1) + 3 * t * t * (1 - x2);
    };
    let parameter = progress;
    for (let index = 0; index < 6; index++) {
      const gradient = slope(parameter);
      if (Math.abs(gradient) <= Number.EPSILON) break;
      parameter = clamp(parameter - (axis(parameter, x1, x2) - progress) / gradient, 0, 1);
    }
    return axis(parameter, y1, y2);
  };
  const easeOutExpo = (t) => cubicBezier(clamp(t, 0, 1), 0.16, 1, 0.3, 1);
  const easeOutCubic = (t) => cubicBezier(clamp(t, 0, 1), 0.33, 1, 0.68, 1);
  const easeInOut = (t) =>
    t < 0.5 ? 2 * t * t : 1 - ((-2 * t + 2) * (-2 * t + 2)) / 2;

  const text = (ratio) => Math.round(BASE_TEXT * ratio);
  const TITLE = 1.69;
  const BODY = 1;
  const TINY = 0.77;

  // ---------- springs, from gpui ----------

  const TOLERANCE = 1e-4;

  class Spring {
    constructor(stiffness, damping, mass = 1) {
      this.stiffness = stiffness;
      this.damping = damping;
      this.mass = mass;
    }

    canonical() {
      return [
        Math.sqrt(this.stiffness / this.mass),
        this.damping / (2 * Math.sqrt(this.stiffness * this.mass)),
      ];
    }

    propagator(delta) {
      const [frequency, ratio] = this.canonical();
      if (ratio < 1 - TOLERANCE) {
        const decay = ratio * frequency;
        const damped = frequency * Math.sqrt(1 - ratio * ratio);
        const exponential = Math.exp(-decay * delta);
        const sine = Math.sin(damped * delta);
        const cosine = Math.cos(damped * delta);
        const sineOver = sine / damped;
        return [
          [exponential * (cosine + decay * sineOver), exponential * sineOver],
          [-exponential * frequency * frequency * sineOver, exponential * (cosine - decay * sineOver)],
        ];
      }
      if (ratio > 1 + TOLERANCE) {
        const root = Math.sqrt(ratio * ratio - 1);
        const sum = ratio + root;
        const slow = -frequency / sum;
        const fast = -frequency * sum;
        const denominator = slow - fast;
        const slowExp = Math.exp(slow * delta);
        const fastExp = Math.exp(fast * delta);
        return [
          [(-fast * slowExp + slow * fastExp) / denominator, (slowExp - fastExp) / denominator],
          [slow * fast * (fastExp - slowExp) / denominator, (slow * slowExp - fast * fastExp) / denominator],
        ];
      }
      const exponential = Math.exp(-frequency * delta);
      return [
        [exponential * (1 + frequency * delta), exponential * delta],
        [-exponential * frequency * frequency * delta, exponential * (1 - frequency * delta)],
      ];
    }

    step(state, target, delta) {
      const [[a, b], [c, d]] = this.propagator(delta);
      const displacement = state.position - target;
      return {
        position: target + a * displacement + b * state.velocity,
        velocity: c * displacement + d * state.velocity,
      };
    }

    settled(state, target, epsilon) {
      const [frequency] = this.canonical();
      return (
        Math.abs(state.position - target) <= epsilon &&
        Math.abs(state.velocity) <= epsilon * frequency
      );
    }
  }

  const LYRICS_SCROLL = new Spring(170, 23, 1);
  const LYRICS_ROW = new Spring(210, 22, 1);
  const lagSpring = (along) => {
    const frequency = 1 - LAG_STAGGER * clamp(along, 0, 1);
    return new Spring(
      LYRICS_ROW.stiffness * frequency * frequency,
      LYRICS_ROW.damping * frequency,
      LYRICS_ROW.mass,
    );
  };

  // ---------- the song ----------

  const SONG = [
    { text: "The street is quiet now", start: 0, end: 6.4 },
    { text: "and every window holds a light", start: 6.4, end: 12.6 },
    { text: "I follow paper lanterns down the road", start: 12.6, end: 20.8 },
    {
      text: "past the houses where we used to live",
      start: 20.8,
      end: 29.2,
      lanes: [{ text: "(where we used to live)", start: 23.2, end: 28.6 }],
    },
    { text: "Somewhere a kettle sings", start: 33.0, end: 38.2 },
    { text: "and someone laughs behind a door", start: 38.2, end: 44.6 },
    { text: "I keep your voice in every room", start: 51.4, end: 58.8 },
    { text: "a little louder than the rain", start: 58.8, end: 65.2 },
    { text: "The road goes on without an end", start: 65.2, end: 72.8 },
    { text: "and still the lanterns find their way", start: 72.8, end: 80.4 },
    { text: "back to you", start: 80.4, end: 86.0, hold: true },
  ];
  const TRACK = { title: "Paper Lanterns", artist: "Mara Ellison", album: "Paper Lanterns" };
  const CREDIT = { from: "Lyrics from LRCLIB", url: "https://lrclib.net", by: "Written by Mara Ellison, Kenji Sato" };

  const wordsOf = (line, start, end, hold) => {
    const parts = line.match(/\S+\s*/g) || [];
    const weights = parts.map((part) => {
      const word = part.trim();
      const vowels = (word.match(/[aeiouy]+/gi) || []).length;
      return Math.max(word.length, 1) + vowels * 0.5;
    });
    if (hold && weights.length) weights[weights.length - 1] *= 2.2;
    const total = weights.reduce((sum, weight) => sum + weight, 0) || 1;
    let at = start;
    return parts.map((part, index) => {
      const length = ((end - start) * weights[index]) / total;
      const word = { text: part, start: at, end: at + length };
      at += length;
      return word;
    });
  };

  const lines = SONG.map((entry, index) => {
    const words = wordsOf(entry.text, entry.start, entry.end, entry.hold);
    return {
      ...entry,
      index,
      words,
      lanes: (entry.lanes || []).map((lane) => ({ ...lane })),
      end: words.length ? words[words.length - 1].end : entry.end,
      risen: [],
      laneShown: 0,
      arrivedAt: -1,
    };
  });
  const END = lines[lines.length - 1].end;

  const breaks = [];
  lines.forEach((line, index) => {
    const previous = index === 0 ? 0 : lines[index - 1].end;
    const gap = line.start - previous;
    if (gap >= INSTRUMENTAL_BREAK) breaks.push({ before: index, start: line.start - gap, end: line.start, drift: { position: 0, velocity: 0 } });
  });

  // ---------- colours ----------

  const FOREGROUND = [250, 250, 250];
  const PRIMARY = [250, 250, 250];
  const css = ([r, g, b, a]) => `rgba(${r}, ${g}, ${b}, ${a})`;
  const fade = (color, alpha) => [...color.slice(0, 3), color[3] * alpha];
  const mix = (from, to, delta) =>
    from.map((channel, index) => channel + (to[index] - channel) * delta);

  // ---------- state ----------

  const state = {
    position: 22.2,
    playing: true,
    pinned: true,
    active: undefined,
    breaking: null,
    departing: null,
    arrivedAt: -1,
    departedAt: -1,
    now: 0,
    verse: 27,
    lane: 14,
    activeSize: 29,
    lineHeight: 36.25,
    soft: 32.4,
    pin: 0,
    pace: Infinity,
    follow: { position: 0, velocity: 0 },
    seen: 0,
    flying: false,
    flew: true,
    lastFrame: performance.now() / 1000,
    drift: 0,
    lastHaze: -1,
    idle: 0,
    hovered: null,
    fading: null,
    fadingAt: -1,
    held: null,
    rising: null,
    sankAt: -1,
    over: null,
    measureAt: 0,
  };

  const sheet = document.getElementById("sheet");
  const lyrics = document.getElementById("lyrics");
  const follow = document.getElementById("follow");

  // ---------- the sheet ----------

  const el = (tag, className) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    return node;
  };

  const MUSIC_NOTE = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="8" cy="18" r="4"/><path d="M12 18V2l7 4"/></svg>`;

  const verseRow = (line) => {
    const row = el("div", "row verse");
    row.dataset.line = line.index;
    row.setAttribute("role", "button");
    row.setAttribute("aria-label", line.text);
    row.setAttribute("aria-posinset", `${line.index + 1}`);
    row.setAttribute("aria-setsize", `${lines.length}`);
    row.tabIndex = 0;
    row.addEventListener("click", () => seek(line.start));
    row.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        seek(line.start);
      }
    });

    const content = el("div", "content");
    const primary = el("div", "primary");
    const base = el("span", "base");
    const sung = el("span", "sung");
    sung.setAttribute("aria-hidden", "true");
    primary.append(base, sung);

    line.words.forEach((word, index) => {
      const plain = el("span", "word");
      plain.textContent = word.text;
      plain.dataset.word = index;
      base.append(plain);
    });

    content.append(primary);

    if (line.lanes.length) {
      const group = el("div", "lanes");
      const inner = el("div", "lanes-inner");
      line.lanes.forEach((lane) => {
        const laneEl = el("div", "lane");
        laneEl.textContent = lane.text;
        inner.append(laneEl);
        lane.el = laneEl;
      });
      group.append(inner);
      content.append(group);
      line.lanesEl = group;
      line.lanesInner = inner;
    }

    row.append(content);
    line.row = row;
    line.content = content;
    line.primary = primary;
    line.base = base;
    line.sung = sung;
    return row;
  };

  const breakRow = (brk) => {
    const row = el("div", "row");
    const button = el("div", "break");
    button.setAttribute("role", "button");
    button.setAttribute("aria-label", "Instrumental break");
    button.tabIndex = 0;
    button.innerHTML = MUSIC_NOTE + MUSIC_NOTE + MUSIC_NOTE;
    button.addEventListener("click", () => seek(brk.start));
    button.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        seek(brk.start);
      }
    });
    row.append(button);
    brk.row = row;
    brk.el = button;
    brk.icons = [...button.querySelectorAll("svg")];
    return row;
  };

  const creditRow = () => {
    const row = el("div", "row credit");
    const link = document.createElement("a");
    link.href = CREDIT.url;
    link.target = "_blank";
    link.rel = "noreferrer";
    link.textContent = CREDIT.from;
    row.append(link);
    if (CREDIT.by) {
      const by = el("div");
      by.textContent = CREDIT.by;
      row.append(by);
    }
    return row;
  };

  {
    const fragment = document.createDocumentFragment();
    lines.forEach((line) => {
      const brk = breaks.find((item) => item.before === line.index);
      if (brk) fragment.append(breakRow(brk));
      fragment.append(verseRow(line));
    });
    fragment.append(creditRow());
    lyrics.append(fragment);
  }

  // ---------- sizes ----------

  const frameScale = () =>
    clamp(Math.min(window.innerWidth / LYRICS_FRAME.width, window.innerHeight / LYRICS_FRAME.height), 1, LYRICS_FRAME_MOST);

  const maskGradient = (fadeBy) => {
    const stops = [];
    const steps = 12;
    for (let index = 0; index <= steps; index++) {
      const t = index / steps;
      const s = t * t * (3 - 2 * t);
      stops.push(`rgba(0, 0, 0, ${s.toFixed(4)}) ${(t * fadeBy).toFixed(2)}px`);
    }
    const bottom = [];
    for (let index = steps; index >= 0; index--) {
      const t = index / steps;
      const s = t * t * (3 - 2 * t);
      bottom.push(`rgba(0, 0, 0, ${s.toFixed(4)}) calc(100% - ${(t * fadeBy).toFixed(2)}px)`);
    }
    return `linear-gradient(to bottom, ${[
      ...stops,
      `#000 calc(100% - ${fadeBy.toFixed(2)}px)`,
      ...bottom,
    ].join(", ")})`;
  };

  const layout = () => {
    const root = document.documentElement.style;
    const frame = frameScale();
    const verse = (text(TITLE) + FULLSCREEN_VERSE_GROWTH) * frame;
    const lane = text(BODY) * frame;
    const activeSize = verse + ACTIVE_VERSE_GROWTH;
    const fadeBy = verse * VERSE_FADE;

    state.verse = verse;
    state.lane = lane;
    state.activeSize = activeSize;
    state.lineHeight = activeSize * LEADING;
    state.soft = verse * REVEAL;
    state.pin = Math.max(sheet.clientHeight * PIN, 72);

    root.setProperty("--verse", `${verse}px`);
    root.setProperty("--lane", `${lane}px`);
    root.setProperty("--active", `${activeSize}px`);
    root.setProperty("--line", `${state.lineHeight}px`);
    root.setProperty("--gap", `${verse * VERSE_GAP}px`);
    root.setProperty("--side", `${verse * VERSE_SIDE_PADDING}px`);
    root.setProperty("--vpad", `${verse * VERSE_PADDING}px`);
    root.setProperty("--fade", `${fadeBy}px`);
    root.setProperty("--soft", `${state.soft}px`);
    root.setProperty("--glow", `${Math.max(verse * GLOW_BLUR, GLOW_BLUR_LEAST)}px`);
    root.setProperty("--pin", `${state.pin}px`);

    const mask = maskGradient(fadeBy);
    sheet.style.maskImage = mask;
    sheet.style.webkitMaskImage = mask;

    // The cover column.
    const meta = Math.round(text(TITLE) * 1.2) + REM * 0.25 + Math.round(text(BODY) * 1.2);
    const foot = REM * 1.5 + 2;
    const stack = REM * 1.25 * 2 + foot + meta;
    const dock = 76 * 1.15;
    const cover = Math.max(
      Math.min(
        window.innerHeight * 0.46,
        window.innerHeight - (stack + dock),
        window.innerWidth * 0.34,
        520,
      ),
      96,
    );
    root.setProperty("--cover", `${cover}px`);
    const column = (window.innerWidth - REM * (2 * 2 + 2)) / 2;
    root.setProperty("--deck", `${Math.min(420, Math.max(column, 0))}px`);
    root.setProperty("--clock", `${text(TINY) * 3.4}px`);

    measure();
    buildKaraoke();
    makeRoom();
    updateHaze(true);
    pinNow();
  };

  const makeRoom = () => {
    const rows = lyrics.children;
    const last = rows[rows.length - 1];
    const tail = last ? last.getBoundingClientRect().height : 0;
    sheet.style.paddingBottom = `${Math.max(sheet.clientHeight * (1 - PIN) - tail, 72)}px`;
  };

  // ---------- measuring the sheet ----------

  const segmenter = new Intl.Segmenter(undefined, { granularity: "grapheme" });

  const letterRects = (word) => {
    const node = word.firstChild;
    if (!node || node.nodeType !== Node.TEXT_NODE) return [];
    const value = node.textContent;
    const range = document.createRange();
    const out = [];
    for (const part of segmenter.segment(value)) {
      range.setStart(node, part.index);
      range.setEnd(node, part.index + part.segment.length);
      const rect = range.getBoundingClientRect();
      out.push({ text: part.segment, left: rect.left, width: rect.width, top: rect.top });
    }
    return out;
  };

  const measure = () => {
    lines.forEach((line) => {
      const origin = line.primary.getBoundingClientRect();
      const plan = {
        fragments: [],
        spoken: [],
        rows: [],
        widths: [],
        cells: [],
        letters: [],
      };
      const byTop = new Map();
      [...line.base.children].forEach((wordEl, fragment) => {
        const rect = wordEl.getBoundingClientRect();
        const top = Math.round(wordEl.offsetTop);
        if (!byTop.has(top)) byTop.set(top, { fragments: [], cells: [], letters: [], width: 0 });
        const row = byTop.get(top);
        row.fragments.push(fragment);
        plan.fragments.push(wordEl.textContent);
        plan.spoken.push(fragment);
        plan.widths.push(rect.width);
        for (const letter of letterRects(wordEl)) {
          row.cells.push({ x: letter.left - origin.left, f: fragment });
          row.letters.push(letter.text);
          row.width = Math.max(row.width, letter.left - origin.left + letter.width);
        }
      });
      const tops = [...byTop.keys()].sort((a, b) => a - b);
      plan.rows = tops.map((top) => byTop.get(top).fragments);
      plan.cells = tops.map((top) => byTop.get(top).cells);
      plan.letters = tops.map((top) => byTop.get(top).letters);
      plan.tops = tops;
      plan.widthsByRow = tops.map((top) => byTop.get(top).width);
      line.plan = plan;
      buildSung(line);
    });
    state.lastHaze = -1;
  };

  // One container per visual row of the sung copy, and for every cell a letter
  // box built the way `risen_row` builds one: a halo, the letter itself, the
  // fully lit copy and the swept copy clipped at the fill's front.
  const buildSung = (line) => {
    line.sung.replaceChildren();
    const bleed = state.verse * SLICE_BLEED;
    line.sungRows = line.plan.rows.map((_, index) => {
      const container = el("div", "sung-row");
      container.style.top = `${line.plan.tops[index]}px`;
      const letters = line.plan.letters[index].map((text) => {
        const holder = el("span", "letter");
        holder.style.top = `${-bleed}px`;
        holder.style.bottom = `${-bleed}px`;
        const glyph = (className) => {
          const span = el("span", `letter-glyph ${className}`.trim());
          span.textContent = text;
          span.style.top = `${bleed}px`;
          holder.append(span);
          return span;
        };
        const halo = glyph("halo");
        const plain = glyph("plain");
        const full = glyph("full");
        const sweep = el("span", "letter-sweep");
        const sweepGlyph = el("span", "letter-glyph");
        sweepGlyph.textContent = text;
        sweepGlyph.style.top = `${bleed}px`;
        sweep.append(sweepGlyph);
        holder.append(sweep);
        container.append(holder);
        return { holder, halo, plain, full, sweep, sweepGlyph, mask: "" };
      });
      line.sung.append(container);
      return { container, letters };
    });
  };

  // ---------- karaoke maths ----------

  const spokenUnits = (plan, windows) => {
    const units = [];
    const moments = [];
    let index = 0;
    while (index < plan.spoken.length) {
      const word = plan.spoken[index];
      let count = 0;
      while (index + count < plan.spoken.length && plan.spoken[index + count] === word) count++;
      const [start, end] = windows[word] || [0, 0];
      const unspaced =
        count > 1 &&
        plan.fragments.slice(index, index + count).every((fragment) =>
          [...fragment].every((letter) => wide(letter) || /\s/.test(letter)),
        );
      if (unspaced) {
        const span = Math.max(end - start, 0);
        for (let part = 0; part < count; part++) {
          units.push(moments.length);
          moments.push([start + span * (part / count), start + span * ((part + 1) / count)]);
        }
      } else {
        for (let part = 0; part < count; part++) units.push(moments.length);
        moments.push([start, end]);
      }
      index += count;
    }
    return { units, moments };
  };

  const karaokeWindow = (lineStart, words, index) => {
    const word = words[index];
    const start = index === 0 ? Math.min(lineStart, word.start) : word.start;
    const sung = Math.max(word.end, start);
    const next = words[index + 1];
    const end = next
      ? sung > start
        ? Math.min(Math.max(next.start, start), sung)
        : Math.max(next.start, start)
      : sung;
    return [start, end];
  };

  const lettersIn = (word) => Math.max([...word.text.trim()].length, 1);

  const pacedWindows = (windows, words, pace) => {
    if (!Number.isFinite(pace)) return windows;
    let free = 0;
    return windows.map(([start, end], index) => {
      const begin = Math.min(Math.max(start, free), start + PACE_LAG);
      const least = lettersIn(words[index]) / pace;
      const finish = Math.max(Math.min(begin + least, end + PACE_LAG), end, begin);
      free = finish;
      return [begin, finish];
    });
  };

  const rising = (start, end, at) => {
    const held = end - start;
    const span = Math.max(held, RISE_LEAST);
    const progress = progressBetween(start, start + span, at);
    return 1 - (1 - progress) * (1 - progress);
  };

  const glowing = (start, end, held, at) => {
    const weight = clamp((held - GLOW_SHORT) / (GLOW_LONG - GLOW_SHORT), 0, 1);
    if (weight <= 0 || at < start) return 0;
    const sung = end - start;
    const fadeBy = Math.min(sung / 3, GLOW_FADE);
    const gone = easeInOut(progressBetween(end, end + fadeBy, at));
    const longer = easeInOut(clamp((held - GLOW_LONG) / (GLOW_LONGEST - GLOW_LONG), 0, 1));
    const swell = easeInOut(progressBetween(start, start + sung / 2, at));
    return (GLOW * weight + (GLOW_MOST - GLOW) * longer * swell) * (1 - gone);
  };

  const swelling = (start, end, held, at, letter, letters) => {
    const weight = easeInOut(clamp((held - SWELL_SHORT) / (SWELL_LONG - SWELL_SHORT), 0, 1));
    if (weight <= 0) return 0;
    const sung = end - start;
    const along = letter / Math.max(letters, 1);
    const from = start + sung * (SWELL_SPREAD * along);
    const grow = easeInOut(progressBetween(from, from + sung * SWELL_GROW, at));
    const settleFrom = end + SWELL_WAVE * along;
    const settle = easeInOut(progressBetween(settleFrom, settleFrom + SWELL_SETTLE, at));
    return SWELL * weight * grow * (1 - settle);
  };

  const monotone = (keys, at) => {
    if (!keys.length) return 0;
    const first = keys[0][0];
    const last = keys[keys.length - 1];
    if (at <= first) return 0;
    if (at >= last[0]) return last[1];
    let segment = 0;
    for (let index = 0; index < keys.length - 1; index++) {
      if (at < keys[index + 1][0]) {
        segment = index;
        break;
      }
    }
    const slope = (index) =>
      (keys[index + 1][1] - keys[index][1]) / Math.max(keys[index + 1][0] - keys[index][0], Number.EPSILON);
    const span = (index) => keys[index + 1][0] - keys[index][0];
    const tangent = (index) => {
      if (index === 0 || index + 1 >= keys.length) return 0;
      const before = slope(index - 1);
      const after = slope(index);
      if (before <= 0 || after <= 0) return 0;
      const left = span(index - 1);
      const right = span(index);
      const w1 = 2 * right + left;
      const w2 = right + 2 * left;
      return (w1 + w2) / (w1 / before + w2 / after);
    };
    const [t0, x0] = keys[segment];
    const x1 = keys[segment + 1][1];
    const h = Math.max(span(segment), Number.EPSILON);
    const s = clamp((at - t0) / h, 0, 1);
    const s2 = s * s;
    const s3 = s2 * s;
    return (
      (2 * s3 - 3 * s2 + 1) * x0 +
      (s3 - 2 * s2 + s) * h * tangent(segment) +
      (-2 * s3 + 3 * s2) * x1 +
      (s3 - s2) * h * tangent(segment + 1)
    );
  };

  const progressBetween = (start, end, at) => {
    if (at < start) return 0;
    if (at >= end) return 1;
    return clamp((at - start) / Math.max(end - start, 1e-6), 0, 1);
  };

  const wide = (letter) =>
    /[\u2E80-\u303E\u3041-\u33FF\u3400-\u4DBF\u4E00-\u9FFF\uA000-\uA4CF\uAC00-\uD7AF\uF900-\uFAFF\uFF00-\uFF60]/.test(letter);

  const separable = (left, right) => {
    if (/^\s/.test(right)) return false;
    if (/\s$/.test(left)) return true;
    const a = left[left.length - 1];
    const b = right[0];
    if (!a || !b) return false;
    if (!wide(a) || !wide(b)) return true;
    return /[)\]}、。，．！？]$/.test(a) || /[(\[{（「『]$/.test(b);
  };

  // How far the fill has reached across one row at `position`. The app's
  // `revealed`: a monotone curve through every word's start and end.
  const revealed = (line, index, position, fadeBy) => {
    const fragments = line.plan.rows[index];
    const widths = line.plan.widths;
    const keys = [];
    const key = (at, reach) => {
      const last = keys[keys.length - 1];
      if (last && at <= last[0]) last[1] = Math.max(last[1], reach);
      else keys.push([at, Math.max(reach, last ? last[1] : 0)]);
    };
    let offset = 0;
    let start = 0;
    while (start < fragments.length) {
      const first = fragments[start];
      const word = first;
      const from = offset;
      offset += widths[first] || 0;
      let last = first;
      start++;
      while (start < fragments.length && fragments[start] === word) {
        last = fragments[start];
        offset += widths[last] || 0;
        start++;
      }
      const window = line.windows[word];
      if (!window) continue;
      const [begin, end] = window;
      const span = Math.max(end - Math.min(begin, end), 0);
      key(begin + span * 0, from);
      key(begin + span * 1, offset);
    }
    const front = monotone(keys, position);
    const reach = offset > 0 ? front * ((offset + fadeBy) / offset) : 0;
    return { shown: reach > 0, width: reach, share: 1, soft: fadeBy, timed: front, rowWidth: offset };
  };

  const updateSung = () => {
    const position = state.position;
    state.rise = letterRise();
    const bleed = state.verse * SLICE_BLEED;
    lines.forEach((line) => {
      const visible = primaryKaraokeVisible(line, position);
      // The letters stand in for the base text while they are drawn, the way
      // `risen_row` keeps an invisible copy only for the row's layout.
      line.base.style.color = visible ? "transparent" : "";
      line.sung.style.display = visible ? "" : "none";
      if (!visible) return;
      // The lit copies fade out once the line is left behind; the letters
      // themselves stay in the line's own shade.
      const fadeOut = 1 - primaryKaraokeFade(line, position);
      line.plan.rows.forEach((_, index) => {
        const row = line.sungRows[index];
        const reveal = revealed(line, index, position, state.soft);
        const marks = marksOf(line, index, reveal, 1);
        row.letters.forEach((letter, cell) => {
          const mark = marks[cell];
          if (!mark) return;
          // A swollen letter is drawn at the size it has grown to rather than
          // scaled, and its box is the letter's own box at that size.
          const drawn = mark.grown > 0
            ? (Math.round((state.activeSize * (1 + mark.grown)) / SIZE_STEP) * SIZE_STEP) / state.activeSize
            : 1;
          const width = mark.end - mark.start;
          const reached = reveal.width - mark.start;
          const glow = reveal.shown && width > 0
            ? mark.glow * easeInOut(clamp((reveal.timed - mark.start) / width, 0, 1))
            : 0;
          const lit = [250, 250, 250, fadeOut * (1 - GLOW_SEE * Math.min(glow / GLOW_MOST, 1))];
          const near = mark.anchor + (mark.start - mark.anchor) * (1 + mark.grown);
          const lift = state.rise * mark.share + state.activeSize * BASELINE * (drawn - 1);
          const inner = bleed * drawn;
          const full = reveal.shown && reached - reveal.soft >= width + bleed;
          const partly = reveal.shown && !full && reached > -bleed;

          letter.holder.style.left = `${near}px`;
          letter.holder.style.width = `${(width + bleed * 2) * drawn}px`;
          letter.holder.style.transform = lift > 0 ? `translateY(${-lift}px)` : "";
          for (const glyph of [letter.halo, letter.plain, letter.full, letter.sweepGlyph]) {
            glyph.style.left = `${inner}px`;
            glyph.style.fontSize = `${state.activeSize * drawn}px`;
          }
          letter.halo.style.display = glow > 0 ? "" : "none";
          if (glow > 0) {
            const blur = Math.max(state.verse * GLOW_BLUR, GLOW_BLUR_LEAST) * drawn;
            letter.halo.style.textShadow = `0 0 ${blur}px rgba(250, 250, 250, ${glow * fadeOut})`;
          }
          letter.full.style.display = full ? "" : "none";
          if (full) letter.full.style.color = css(lit);
          letter.sweep.style.display = partly ? "" : "none";
          if (partly) {
            letter.sweep.style.width = `${(reached + bleed) * drawn}px`;
            const mask = `linear-gradient(to right, #000 calc(100% - ${reveal.soft * drawn}px), transparent 100%)`;
            if (letter.mask !== mask) {
              letter.mask = mask;
              letter.sweep.style.maskImage = mask;
              letter.sweep.style.webkitMaskImage = mask;
            }
            letter.sweepGlyph.style.color = css(lit);
          }
        });
      });
    });
  };

  const letterRise = () =>
    Math.max(Math.round(state.verse * LETTER_RISE * (window.devicePixelRatio || 1)), 1) / (window.devicePixelRatio || 1);

  // risen_row's marks: every letter's place and how it moves at `position`.
  const marksOf = (line, index, reveal, fit) => {
    const cells = line.plan.cells[index];
    const units = line.units;
    const moments = line.moments;
    const unitOf = (fragment) => units[fragment] ?? fragment;
    const spanOf = (first, last) => {
      const start = moments[first]?.[0];
      const end = moments[last]?.[1];
      if (start === undefined || end === undefined) return null;
      let held = 0;
      for (let at = first; at <= last; at++) {
        held = Math.max(held, moments[at][1] - moments[at][0]);
      }
      return [start, end, held];
    };
    const riseOf = (first, last) => {
      const span = spanOf(first, last);
      return span ? rising(span[0], span[1], state.position) : 0;
    };
    const glowOf = (first, last) => {
      const span = spanOf(first, last);
      return span && sungGlow() ? glowing(span[0], span[1], span[2], state.position) : 0;
    };
    const swellsOf = (first, last) => {
      const span = spanOf(first, last);
      return span ? span[2] > SWELL_SHORT : false;
    };
    const swellOf = (first, last, letter, letters) => {
      const span = spanOf(first, last);
      return span && sungSwell() ? swelling(span[0], span[1], span[2], state.position, letter, letters) : 0;
    };

    const syllables = [];
    let first = 0;
    while (first < cells.length) {
      const word = unitOf(cells[first].f);
      let count = 0;
      while (first + count < cells.length && unitOf(cells[first + count].f) === word) count++;
      syllables.push({ word, first, count });
      first += count;
    }

    const marks = [];
    let at = 0;
    while (at < syllables.length) {
      let joined = 0;
      while (at + joined + 1 < syllables.length) {
        const next = syllables[at + joined + 1].first;
        if (separable(line.plan.fragments[cells[next - 1].f], line.plan.fragments[cells[next].f])) break;
        joined++;
      }
      const group = syllables.slice(at, at + joined + 1);
      const startSyl = group[0];
      const endSyl = group[group.length - 1];
      const cellsEnd = endSyl.first + endSyl.count;
      const from = cells[startSyl.first].x * fit;
      const end = cells[cellsEnd] ? cells[cellsEnd].x * fit : reveal.rowWidth;
      const anchor = cellsEnd >= cells.length ? from : (from + end) / 2;
      const share = moving()
        ? Math.round(riseOf(startSyl.word, endSyl.word) * riseSteps()) / riseSteps()
        : 0;
      const big = sungSwell() && swellsOf(startSyl.word, endSyl.word);
      const glow = glowOf(startSyl.word, endSyl.word);
      const room = cellsEnd >= cells.length
        ? 1
        : Math.min((SWELL_ROOM * 2 * state.activeSize) / Math.max(end - from, 1) / SWELL, 1);
      const letters = cellsEnd - startSyl.first;
      for (let cell = startSyl.first; cell < cellsEnd; cell++) {
        const letter = cell - startSyl.first;
        marks.push({
          start: cells[cell].x * fit,
          end: cells[cell + 1] ? cells[cell + 1].x * fit : reveal.rowWidth,
          anchor,
          share,
          glow,
          grown: big ? room * swellOf(startSyl.word, endSyl.word, letter, letters) : 0,
        });
      }
      at += group.length;
    }
    return marks;
  };

  const moving = () => state.rise > 0;
  const riseSteps = () =>
    Math.max(Math.ceil((state.rise * (window.devicePixelRatio || 1)) / RISE_STEP), 1);
  const sungGlow = () => true;
  const sungSwell = () => true;

  const primaryKaraokeVisible = (line, position) => {
    if (state.active === line.index) return true;
    return position >= line.start && position < line.end + karaokeTail();
  };
  const karaokeTail = () => Math.max(PACE_LAG + SWELL_SETTLE + SWELL_WAVE, CONTROL);
  const primaryKaraokeFade = (line, position) => {
    if (state.active === line.index) return 0;
    return progressBetween(line.end, line.end + CONTROL, position);
  };

  // ---------- pacing ----------

  const paceLimit = () => {
    const paces = [];
    lines.forEach((line) => {
      line.words.forEach((word, index) => {
        const [from, to] = karaokeWindow(line.start, line.words, index);
        paces.push(lettersIn(word) / Math.max(to - from, 0.01));
      });
    });
    if (!paces.length) return Infinity;
    paces.sort((a, b) => a - b);
    const median = paces[Math.floor(paces.length / 2)];
    return Math.max(median * PACE_HEADROOM, PACE_LEAST);
  };

  const buildKaraoke = () => {
    state.pace = paceLimit();
    lines.forEach((line) => {
      const windows = line.words.map((_, index) => karaokeWindow(line.start, line.words, index));
      line.windows = pacedWindows(windows, line.words, state.pace);
      const { units, moments } = spokenUnits(line.plan, line.windows);
      line.units = units;
      line.moments = moments;
    });
  };

  // ---------- the active row ----------

  const activeLineAt = (position) => {
    let found = null;
    lines.forEach((line) => {
      if (line.start <= position) found = line.index;
    });
    return found;
  };

  const activeBreakAt = (position) =>
    breaks.find((brk) => position >= brk.start && position < brk.end) || null;

  const focusElement = () => {
    if (state.breaking) return state.breaking.row;
    if (state.active !== null && state.active !== undefined) return lines[state.active].row;
    return null;
  };

  const shade = (line, singing) => {
    const ended = (state.active !== null && state.active !== undefined && line.index < state.active) || lineDone(line);
    const worded = line.words.length > 0;
    if (singing && worded) return [250, 250, 250, QUIET];
    if (singing) return [250, 250, 250, 1];
    if (ended) return [250, 250, 250, QUIET * PAST];
    return [250, 250, 250, QUIET * AHEAD];
  };

  const lineDone = (line) => state.position >= line.end;

  const applyActive = () => {
    lines.forEach((line) => {
      const active = state.active === line.index;
      line.row.classList.toggle("active", active);
      if (active) line.row.setAttribute("aria-selected", "true");
      else line.row.removeAttribute("aria-selected");
      if (!active) {
        line.risen.forEach((on, index) => {
          if (on) {
            line.risen[index] = false;
          }
        });
      }
    });
    updateHaze(true);
  };

  // ---------- per-frame motion ----------

  const ramp = (at) => {
    if (at < 0) return 1;
    return easeOutExpo(clamp((state.now - at) / BASE, 0, 1));
  };

  const steppedSize = (size) => Math.round(size / SIZE_STEP) * SIZE_STEP;

  const updateVerses = () => {
    lines.forEach((line) => {
      const active = state.active === line.index;
      const departing = state.departing === line.index && state.now - state.departedAt < BASE;
      let size = state.verse;
      let colour = shade(line, false);

      line.row.classList.toggle("active", active);
      if (active) line.row.setAttribute("aria-selected", "true");
      else line.row.removeAttribute("aria-selected");

      if (active) {
        const grow = ramp(state.arrivedAt);
        size = state.verse + steppedSize((state.activeSize - state.verse) * grow);
        colour = mix(shade(line, false), shade(line, true), grow);
      } else if (departing) {
        const shrink = ramp(state.departedAt);
        size = state.verse + steppedSize((state.activeSize - state.verse) * (1 - shrink));
        colour = mix(shade(line, true), shade(line, false), shrink);
      }
      line.size = size;
      line.row.style.fontSize = `${size}px`;
      line.row.style.color = css(colour);
    });
    if (state.departing !== null && state.now - state.departedAt >= BASE) state.departing = null;
  };

  // The backing lanes: they unfold under the sung line and fold away as it
  // leaves, over the app's 200ms ease.
  const updateLanes = () => {
    lines.forEach((line) => {
      if (!line.lanesEl) return;
      const active = state.active === line.index;
      const departing = state.departing === line.index;
      const shown = active
        ? easeInOut(clamp((state.now - state.arrivedAt) / BASE, 0, 1))
        : departing
          ? 1 - easeInOut(clamp((state.now - state.departedAt) / BASE, 0, 1))
          : 0;
      line.laneShown = shown;
      const room = line.lanesInner.scrollHeight;
      line.lanesEl.style.maxHeight = `${room * shown}px`;
      line.lanesEl.style.opacity = String(shown);
      line.lanes.forEach((lane) => {
        const lit = active && state.position >= lane.start && state.position < lane.end;
        lane.el.classList.toggle("lit", lit);
      });
    });
  };

  // ---------- hover and press ----------

  const warmthOf = (spot) => {
    if (state.hovered === spot) return 1;
    if (state.fading === spot) return 1 - easeInOut(clamp((state.now - state.fadingAt) / DIM, 0, 1));
    return 0;
  };

  const depthOf = (spot) => {
    if (state.held === spot) return easeInOut(clamp((state.now - state.sankAt) / QUICK, 0, 1));
    if (state.rising === spot) return 1 - easeInOut(clamp((state.now - state.sankAt) / QUICK, 0, 1));
    return 0;
  };

  const updateTouches = () => {
    lines.forEach((line) => {
      const spot = `v${line.index}`;
      const warmth = warmthOf(spot);
      const depth = depthOf(spot);
      line.content.style.backgroundColor = warmth > 0 ? `rgba(80, 80, 80, ${0.2 * warmth})` : "";
      line.content.style.transform = depth > 0 ? `scale(${1 - (1 - PRESSED) * depth})` : "";
    });
    breaks.forEach((brk, index) => {
      const spot = `b${index}`;
      const warmth = warmthOf(spot);
      const depth = depthOf(spot);
      brk.el.style.backgroundColor = warmth > 0 ? `rgba(80, 80, 80, ${0.2 * warmth})` : "";
      brk.el.style.transform = depth > 0 ? `scale(${1 - (1 - PRESSED) * depth})` : "";
    });
    if (state.rising !== null && state.now - state.sankAt >= QUICK) state.rising = null;
    if (state.fading !== null && state.now - state.fadingAt >= DIM) state.fading = null;
  };

  const hover = (spot, over) => {
    if (!over) {
      if (state.over === spot) state.over = null;
      if (state.hovered === spot) {
        state.hovered = null;
        state.fading = spot;
        state.fadingAt = state.now;
      }
      return;
    }
    state.over = spot;
    if (state.hovered === spot) return;
    if (state.fading === spot) state.fading = null;
    if (state.hovered !== null) {
      state.fading = state.hovered;
      state.fadingAt = state.now;
    }
    state.hovered = spot;
  };

  const press = (spot, down) => {
    if (down) {
      if (state.held === spot) return;
      state.held = spot;
      state.rising = null;
      state.sankAt = state.now;
    } else if (state.held === spot) {
      state.held = null;
      state.rising = spot;
      state.sankAt = state.now;
    }
  };

  lines.forEach((line) => {
    line.row.addEventListener("mouseenter", () => hover(`v${line.index}`, true));
    line.row.addEventListener("mouseleave", () => hover(`v${line.index}`, false));
    line.row.addEventListener("mousedown", () => press(`v${line.index}`, true));
    line.row.addEventListener("mouseup", () => press(`v${line.index}`, false));
  });
  breaks.forEach((brk, index) => {
    brk.el.addEventListener("mouseenter", () => hover(`b${index}`, true));
    brk.el.addEventListener("mouseleave", () => hover(`b${index}`, false));
    brk.el.addEventListener("mousedown", () => press(`b${index}`, true));
    brk.el.addEventListener("mouseup", () => press(`b${index}`, false));
  });
  window.addEventListener("mouseup", () => {
    if (state.held) press(state.held, false);
  });

  // ---------- the instrumental rows ----------

  const updateBreaks = () => {
    breaks.forEach((brk) => {
      const progress = progressBetween(brk.start, brk.end, state.position);
      const past = state.position >= brk.end;
      brk.icons.forEach((icon, index) => {
        const note = clamp(progress * 3 - index, 0, 1);
        if (past) {
          icon.style.color = css(fade([250, 250, 250, QUIET], PAST));
        } else {
          const [r, g, b, a] = mix([...FOREGROUND, QUIET * AHEAD], [...PRIMARY, 1], note);
          icon.style.color = `rgba(${r}, ${g}, ${b}, ${a})`;
        }
      });
      brk.el.setAttribute("aria-selected", String(state.breaking === brk));
    });
  };

  // ---------- haze ----------

  const updateHaze = (force) => {
    const top = sheet.scrollTop;
    if (!force && top === state.lastHaze) return;
    state.lastHaze = top;
    const view = sheet.clientHeight;
    lines.forEach((line) => {
      const active = state.active === line.index;
      const spot = `v${line.index}`;
      haze(line.row, line.row.offsetTop - top, view, active, warmthOf(spot));
    });
    breaks.forEach((brk, index) => {
      haze(brk.el, brk.row.offsetTop - top, view, state.breaking === brk, warmthOf(`b${index}`));
    });
  };

  const haze = (element, top, view, active, warmth) => {
    let softness = 0;
    if (!active) {
      const travel = top - view * PIN;
      const reach = travel >= 0 ? view * (1 - PIN) : view * PIN;
      const along = clamp(travel / Math.max(reach, 1), -1, 1);
      softness = Math.pow(Math.abs(along), HAZE);
    }
    // Whatever the pointer rests on comes back into focus.
    const cleared = state.hovered !== null && warmth === 1 ? 0 : softness * (1 - warmth);
    const blur = state.verse * BLUR * cleared;
    const stepped = HAZE_STEP * Math.round(blur / HAZE_STEP);
    element.style.filter = stepped > HAZE_LEAST ? `blur(${stepped}px)` : "";
    element.style.opacity = String(1 - VEIL * cleared);
  };

  // ---------- following ----------

  const maxScroll = () => Math.max(sheet.scrollHeight - sheet.clientHeight, 0);

  const followStep = (dt) => {
    const focus = focusElement();
    let step = 0;
    if (!focus || !state.pinned) {
      state.seen = sheet.scrollTop;
      state.flying = false;
      state.follow = { position: sheet.scrollTop, velocity: 0 };
    } else {
      const target = clamp(focus.offsetTop - state.pin, 0, maxScroll());
      const before = sheet.scrollTop;
      state.follow = LYRICS_SCROLL.step(state.follow, target, dt);
      sheet.scrollTop = state.follow.position;
      const after = sheet.scrollTop;
      step = after - state.seen;
      state.seen = after;
      state.flying = !LYRICS_SCROLL.settled(state.follow, target, 0.001);
      state.flew = target >= before;
    }

    // Each row lags behind the moving sheet on a spring of its own, staggered
    // down the viewport, which is the settle the app draws.
    const view = sheet.clientHeight;
    const beat = Math.min(dt, LAG_STALL);
    const moving = state.flying ? step : 0;
    lines.forEach((line) => {
      const along = clamp(line.row.offsetTop / view, 0, 1);
      lag(line, moving, beat, state.flew ? along : 1 - along, view);
    });
    breaks.forEach((brk) => {
      const along = clamp(brk.row.offsetTop / view, 0, 1);
      lag(brk, moving, beat, state.flew ? along : 1 - along, view);
    });
  };

  const lag = (row, step, beat, along, view) => {
    if (step === 0 && !row.drift) return;
    const most = Math.min(state.verse * LAG, view * LAG_SHARE);
    const held = row.drift || { position: 0, velocity: 0 };
    const state0 = {
      position: clamp(held.position - step * LAG_TRAIL * along, -most, most),
      velocity: held.velocity,
    };
    const spring = lagSpring(along);
    const next = spring.step(state0, 0, beat);
    row.drift = next;
    if (spring.settled(next, 0, LAG_LEAST)) {
      row.drift = null;
      row.row.style.transform = "";
    } else {
      row.row.style.transform = `translateY(${next.position}px)`;
    }
  };

  const pinNow = () => {
    const focus = focusElement();
    if (!focus) return;
    sheet.scrollTop = clamp(focus.offsetTop - state.pin, 0, maxScroll());
    state.follow = { position: sheet.scrollTop, velocity: 0 };
    state.seen = sheet.scrollTop;
  };

  const repin = () => {
    window.clearTimeout(state.idle);
    state.pinned = true;
    state.follow = { position: sheet.scrollTop, velocity: 0 };
    state.seen = sheet.scrollTop;
    follow.classList.remove("shown");
  };

  const unpin = () => {
    window.clearTimeout(state.idle);
    if (state.pinned) {
      state.pinned = false;
      follow.classList.add("shown");
    }
    state.idle = window.setTimeout(repin, SETTLE * 1000);
  };

  const seek = (seconds) => {
    state.position = clamp(seconds, 0, END);
    state.playing = true;
    state.active = undefined;
    state.departing = null;
    state.arrivedAt = -1;
    state.departedAt = -1;
    repin();
    update();
  };

  follow.addEventListener("click", repin);
  sheet.addEventListener("wheel", unpin, { passive: true });
  sheet.addEventListener("touchmove", unpin, { passive: true });
  sheet.addEventListener("scroll", () => updateHaze(false));
  sheet.addEventListener("keydown", (event) => {
    if (["PageDown", "PageUp", "ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) unpin();
  });
  window.addEventListener("resize", layout);

  // ---------- the left column ----------

  const clock = (seconds) => {
    const whole = Math.max(Math.floor(seconds), 0);
    const minutes = Math.floor(whole / 60);
    const rest = whole % 60;
    return `${minutes}:${String(rest).padStart(2, "0")}`;
  };

  const left = {
    elapsed: document.getElementById("clock-elapsed"),
    total: document.getElementById("clock-total"),
    fill: document.getElementById("scrub-fill"),
    thumb: document.getElementById("scrub-thumb"),
    scrubber: document.getElementById("scrubber"),
    play: document.getElementById("play-toggle"),
    playIcon: document.getElementById("play-icon"),
    seekRow: document.getElementById("seek-row"),
  };

  let shownPlaying;
  let shownElapsed;
  const updateLeft = () => {
    const fraction = clamp(state.position / END, 0, 1);
    const elapsed = clock(state.position);
    if (elapsed !== shownElapsed) {
      shownElapsed = elapsed;
      left.elapsed.textContent = elapsed;
      left.total.textContent = clock(END);
    }
    left.fill.style.width = `${fraction * 100}%`;
    left.thumb.style.left = `${fraction * 100}%`;
    left.scrubber.setAttribute("aria-valuenow", String(Math.round(fraction * 100)));
    if (shownPlaying !== state.playing) {
      shownPlaying = state.playing;
      left.playIcon.innerHTML = state.playing ? '<use href="#i-pause" />' : '<use href="#i-play" />';
      left.play.setAttribute("aria-label", state.playing ? "Pause" : "Play");
    }
  };

  left.play.addEventListener("click", () => {
    state.playing = !state.playing;
    updateLeft();
  });

  const seekTo = (event) => {
    const bounds = left.scrubber.getBoundingClientRect();
    const fraction = clamp((event.clientX - bounds.left) / bounds.width, 0, 1);
    state.position = fraction * END;
    state.active = undefined;
    state.departing = null;
    state.arrivedAt = -1;
    state.departedAt = -1;
    update();
  };
  left.scrubber.addEventListener("pointerdown", (event) => {
    left.scrubber.classList.add("held");
    left.scrubber.setPointerCapture(event.pointerId);
    seekTo(event);
  });
  left.scrubber.addEventListener("pointermove", (event) => {
    if (left.scrubber.hasPointerCapture(event.pointerId)) seekTo(event);
  });
  left.scrubber.addEventListener("pointerup", (event) => {
    left.scrubber.classList.remove("held");
    left.scrubber.releasePointerCapture(event.pointerId);
  });

  document.querySelectorAll(".transport-btn[data-toggle]").forEach((button) => {
    button.addEventListener("click", () => button.classList.toggle("on"));
  });

  // ---------- the frame ----------

  const update = () => {
    const brk = activeBreakAt(state.position);
    const active = brk ? null : activeLineAt(state.position);
    if (active !== state.active) {
      if (state.active !== null && state.active !== undefined) {
        state.departing = state.active;
        state.departedAt = state.now;
      }
      if (active !== null) state.arrivedAt = state.now;
      state.active = active;
      // The verse grows into its size and unfolds its lanes over 200ms, so
      // the rows are measured again once they have their final sizes.
      state.measureAt = state.now + BASE + 0.02;
    }
    if (brk !== state.breaking) state.breaking = brk;

    updateVerses();
    updateLanes();
    updateTouches();
    updateSung();
    updateBreaks();
    updateLeft();
  };

  const frame = (milliseconds) => {
    const now = milliseconds / 1000;
    const dt = Math.min(now - state.lastFrame, 0.1);
    state.lastFrame = now;
    state.now = now;
    if (state.playing) {
      state.position = Math.min(state.position + dt, END);
      if (state.position >= END) state.playing = false;
      if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) state.drift += dt;
    }
    if (window.Ambient) window.Ambient.draw(state.drift);
    update();
    followStep(Math.min(dt, 0.064));
    if (state.measureAt && now >= state.measureAt) {
      state.measureAt = 0;
      measure();
      buildKaraoke();
      makeRoom();
      updateHaze(true);
    }
    requestAnimationFrame(frame);
  };

  const start = () => {
    layout();
    state.active = undefined;
    update();
    pinNow();
    requestAnimationFrame(frame);
  };

  if (document.fonts && document.fonts.ready) document.fonts.ready.then(start);
  else start();
})();
