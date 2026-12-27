// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
// Minimal dependency-free QR Code encoder (byte mode, ECC level M, versions
// 1-10). It is used for local p2p:// pairing links; rendering happens through
// SVG DOM nodes so no HTML strings are injected into the page.

interface BlockGroup {
  blocks: number;
  dataCodewords: number;
}

interface BlockLayout {
  totalCodewords: number;
  dataCodewords: number;
  eccPerBlock: number;
  groups: BlockGroup[];
}

const BLOCK_LAYOUTS: Array<BlockLayout | null> = [
  null,
  { totalCodewords: 26, dataCodewords: 16, eccPerBlock: 10, groups: [{ blocks: 1, dataCodewords: 16 }] },
  { totalCodewords: 44, dataCodewords: 28, eccPerBlock: 16, groups: [{ blocks: 1, dataCodewords: 28 }] },
  { totalCodewords: 70, dataCodewords: 44, eccPerBlock: 26, groups: [{ blocks: 1, dataCodewords: 44 }] },
  { totalCodewords: 100, dataCodewords: 64, eccPerBlock: 18, groups: [{ blocks: 2, dataCodewords: 32 }] },
  { totalCodewords: 134, dataCodewords: 86, eccPerBlock: 24, groups: [{ blocks: 2, dataCodewords: 43 }] },
  { totalCodewords: 172, dataCodewords: 108, eccPerBlock: 16, groups: [{ blocks: 4, dataCodewords: 27 }] },
  { totalCodewords: 196, dataCodewords: 124, eccPerBlock: 18, groups: [{ blocks: 4, dataCodewords: 31 }] },
  {
    totalCodewords: 242,
    dataCodewords: 154,
    eccPerBlock: 22,
    groups: [
      { blocks: 2, dataCodewords: 38 },
      { blocks: 2, dataCodewords: 39 },
    ],
  },
  {
    totalCodewords: 292,
    dataCodewords: 182,
    eccPerBlock: 22,
    groups: [
      { blocks: 3, dataCodewords: 36 },
      { blocks: 2, dataCodewords: 37 },
    ],
  },
  {
    totalCodewords: 346,
    dataCodewords: 216,
    eccPerBlock: 26,
    groups: [
      { blocks: 4, dataCodewords: 43 },
      { blocks: 1, dataCodewords: 44 },
    ],
  },
];

const ALIGNMENT_CENTERS: number[][] = [
  [],
  [],
  [6, 18],
  [6, 22],
  [6, 26],
  [6, 30],
  [6, 34],
  [6, 22, 38],
  [6, 24, 42],
  [6, 26, 46],
  [6, 28, 50],
];

const MAX_BYTES = 213;
const SVG_NS = ["http:", "", "www.w3.org", "2000", "svg"].join("/");

function gfMultiply(left: number, right: number): number {
  let result = 0;
  let a = left;
  let b = right;
  for (let index = 0; index < 8; index += 1) {
    if ((b & 1) !== 0) result ^= a;
    const high = (a & 0x80) !== 0;
    a = (a << 1) & 0xff;
    if (high) a ^= 0x1d;
    b >>= 1;
  }
  return result;
}

function reedSolomonDivisor(degree: number): number[] {
  const result = Array.from({ length: degree }, () => 0);
  result[degree - 1] = 1;
  let root = 1;
  for (let i = 0; i < degree; i += 1) {
    for (let j = 0; j < degree; j += 1) {
      result[j] = gfMultiply(result[j] ?? 0, root);
      if (j + 1 < degree) result[j] = (result[j] ?? 0) ^ (result[j + 1] ?? 0);
    }
    root = gfMultiply(root, 0x02);
  }
  return result;
}

function reedSolomonRemainder(data: number[], divisor: number[]): number[] {
  const result = Array.from({ length: divisor.length }, () => 0);
  for (const byte of data) {
    const factor = byte ^ (result.shift() ?? 0);
    result.push(0);
    for (let index = 0; index < divisor.length; index += 1) {
      result[index] = (result[index] ?? 0) ^ gfMultiply(divisor[index] ?? 0, factor);
    }
  }
  return result;
}

function appendBits(bits: number[], value: number, length: number): void {
  for (let index = length - 1; index >= 0; index -= 1) {
    bits.push((value >>> index) & 1);
  }
}

function encodeCodewords(bytes: Uint8Array): { version: number; codewords: number[] } {
  if (bytes.length > MAX_BYTES) {
    throw new Error("qr-payload-too-large");
  }
  let version = 1;
  for (; version <= 10; version += 1) {
    const layout = BLOCK_LAYOUTS[version];
    if (!layout) continue;
    const capacityBits = layout.dataCodewords * 8;
    const countBits = version >= 10 ? 16 : 8;
    const neededBits = 4 + countBits + bytes.length * 8;
    if (neededBits <= capacityBits) break;
  }
  if (version > 10) throw new Error("qr-payload-too-large");
  const layout = BLOCK_LAYOUTS[version];
  if (!layout) throw new Error("qr-payload-too-large");

  const bits: number[] = [];
  appendBits(bits, 0b0100, 4);
  appendBits(bits, bytes.length, version >= 10 ? 16 : 8);
  for (const byte of bytes) appendBits(bits, byte, 8);
  const capacityBits = layout.dataCodewords * 8;
  const terminator = Math.min(4, capacityBits - bits.length);
  for (let index = 0; index < terminator; index += 1) bits.push(0);
  while (bits.length % 8 !== 0) bits.push(0);

  const data: number[] = [];
  for (let index = 0; index < bits.length; index += 8) {
    let value = 0;
    for (let offset = 0; offset < 8; offset += 1) {
      value = (value << 1) | (bits[index + offset] ?? 0);
    }
    data.push(value);
  }
  let pad = 0xec;
  while (data.length < layout.dataCodewords) {
    data.push(pad);
    pad = pad === 0xec ? 0x11 : 0xec;
  }

  const blocks: number[][] = [];
  const eccBlocks: number[][] = [];
  const divisor = reedSolomonDivisor(layout.eccPerBlock);
  let offset = 0;
  for (const group of layout.groups) {
    for (let block = 0; block < group.blocks; block += 1) {
      const chunk = data.slice(offset, offset + group.dataCodewords);
      offset += group.dataCodewords;
      blocks.push(chunk);
      eccBlocks.push(reedSolomonRemainder(chunk, divisor));
    }
  }
  if (offset !== layout.dataCodewords) throw new Error("qr-encoding-failed");

  const maxDataCodewords = Math.max(...blocks.map((block) => block.length));
  const codewords: number[] = [];
  for (let index = 0; index < maxDataCodewords; index += 1) {
    for (const block of blocks) {
      const value = block[index];
      if (value !== undefined) codewords.push(value);
    }
  }
  for (let index = 0; index < layout.eccPerBlock; index += 1) {
    for (const block of eccBlocks) {
      const value = block[index];
      if (value !== undefined) codewords.push(value);
    }
  }
  if (codewords.length !== layout.totalCodewords) {
    throw new Error("qr-encoding-failed");
  }
  return { version, codewords };
}

type Matrix = boolean[][];

function createMatrix(version: number): { modules: Matrix; functions: Matrix; size: number } {
  const size = 17 + version * 4;
  const modules: Matrix = Array.from({ length: size }, () =>
    Array.from({ length: size }, () => false),
  );
  const functions: Matrix = Array.from({ length: size }, () =>
    Array.from({ length: size }, () => false),
  );
  return { modules, functions, size };
}

function setFunction(
  matrix: { modules: Matrix; functions: Matrix; size: number },
  x: number,
  y: number,
  dark: boolean,
): void {
  if (x < 0 || y < 0 || x >= matrix.size || y >= matrix.size) return;
  const row = matrix.modules[y];
  const functionRow = matrix.functions[y];
  if (!row || !functionRow) return;
  row[x] = dark;
  functionRow[x] = true;
}

function drawFinder(matrix: { modules: Matrix; functions: Matrix; size: number }, cx: number, cy: number): void {
  for (let dy = -4; dy <= 4; dy += 1) {
    for (let dx = -4; dx <= 4; dx += 1) {
      const distance = Math.max(Math.abs(dx), Math.abs(dy));
      setFunction(matrix, cx + dx, cy + dy, distance !== 2 && distance !== 4);
    }
  }
}

function drawAlignment(matrix: { modules: Matrix; functions: Matrix; size: number }, cx: number, cy: number): void {
  for (let dy = -2; dy <= 2; dy += 1) {
    for (let dx = -2; dx <= 2; dx += 1) {
      const distance = Math.max(Math.abs(dx), Math.abs(dy));
      setFunction(matrix, cx + dx, cy + dy, distance !== 1);
    }
  }
}

function drawFormatBits(
  matrix: { modules: Matrix; functions: Matrix; size: number },
  mask: number,
): void {
  const data = (0b00 << 3) | mask;
  let remainder = data;
  for (let index = 0; index < 10; index += 1) {
    remainder = (remainder << 1) ^ ((remainder >>> 9) * 0x537);
  }
  const bits = ((data << 10) | remainder) ^ 0x5412;
  for (let index = 0; index <= 5; index += 1) {
    setFunction(matrix, 8, index, ((bits >>> index) & 1) !== 0);
  }
  setFunction(matrix, 8, 7, ((bits >>> 6) & 1) !== 0);
  setFunction(matrix, 8, 8, ((bits >>> 7) & 1) !== 0);
  setFunction(matrix, 7, 8, ((bits >>> 8) & 1) !== 0);
  for (let index = 9; index < 15; index += 1) {
    setFunction(matrix, 14 - index, 8, ((bits >>> index) & 1) !== 0);
  }
  for (let index = 0; index < 8; index += 1) {
    setFunction(matrix, matrix.size - 1 - index, 8, ((bits >>> index) & 1) !== 0);
  }
  for (let index = 8; index < 15; index += 1) {
    setFunction(matrix, 8, matrix.size - 15 + index, ((bits >>> index) & 1) !== 0);
  }
  setFunction(matrix, 8, matrix.size - 8, true);
}

function drawVersionBits(matrix: { modules: Matrix; functions: Matrix; size: number }, version: number): void {
  if (version < 7) return;
  let remainder = version;
  for (let index = 0; index < 12; index += 1) {
    remainder = (remainder << 1) ^ ((remainder >>> 11) * 0x1f25);
  }
  const bits = (version << 12) | remainder;
  for (let index = 0; index < 18; index += 1) {
    const dark = ((bits >>> index) & 1) !== 0;
    const a = matrix.size - 11 + (index % 3);
    const b = Math.floor(index / 3);
    setFunction(matrix, a, b, dark);
    setFunction(matrix, b, a, dark);
  }
}

function drawFunctionPatterns(
  matrix: { modules: Matrix; functions: Matrix; size: number },
  version: number,
): void {
  for (let index = 0; index < matrix.size; index += 1) {
    setFunction(matrix, 6, index, index % 2 === 0);
    setFunction(matrix, index, 6, index % 2 === 0);
  }
  drawFinder(matrix, 3, 3);
  drawFinder(matrix, matrix.size - 4, 3);
  drawFinder(matrix, 3, matrix.size - 4);
  const centers = ALIGNMENT_CENTERS[version] ?? [];
  for (let row = 0; row < centers.length; row += 1) {
    for (let column = 0; column < centers.length; column += 1) {
      const atCorner =
        (row === 0 && column === 0) ||
        (row === 0 && column === centers.length - 1) ||
        (row === centers.length - 1 && column === 0);
      if (atCorner) continue;
      const cx = centers[column];
      const cy = centers[row];
      if (cx !== undefined && cy !== undefined) drawAlignment(matrix, cx, cy);
    }
  }
  drawFormatBits(matrix, 0);
  drawVersionBits(matrix, version);
}

function drawCodewords(
  matrix: { modules: Matrix; functions: Matrix; size: number },
  codewords: number[],
): void {
  let bitIndex = 0;
  for (let right = matrix.size - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5;
    for (let vertical = 0; vertical < matrix.size; vertical += 1) {
      for (let offset = 0; offset < 2; offset += 1) {
        const x = right - offset;
        const upward = ((right + 1) & 2) === 0;
        const y = upward ? matrix.size - 1 - vertical : vertical;
        const functionRow = matrix.functions[y];
        const row = matrix.modules[y];
        if (!functionRow || !row || functionRow[x]) continue;
        const totalBits = codewords.length * 8;
        const dark =
          bitIndex < totalBits &&
          (((codewords[bitIndex >>> 3] ?? 0) >>> (7 - (bitIndex & 7))) & 1) !== 0;
        row[x] = dark;
        bitIndex += 1;
      }
    }
  }
}

function maskBit(mask: number, x: number, y: number): boolean {
  switch (mask) {
    case 0:
      return (x + y) % 2 === 0;
    case 1:
      return y % 2 === 0;
    case 2:
      return x % 3 === 0;
    case 3:
      return (x + y) % 3 === 0;
    case 4:
      return (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0;
    case 5:
      return ((x * y) % 2) + ((x * y) % 3) === 0;
    case 6:
      return (((x * y) % 2) + ((x * y) % 3)) % 2 === 0;
    default:
      return (((x + y) % 2) + ((x * y) % 3)) % 2 === 0;
  }
}

function applyMask(matrix: { modules: Matrix; functions: Matrix; size: number }, mask: number): void {
  for (let y = 0; y < matrix.size; y += 1) {
    const row = matrix.modules[y];
    const functionRow = matrix.functions[y];
    if (!row || !functionRow) continue;
    for (let x = 0; x < matrix.size; x += 1) {
      if (!functionRow[x] && maskBit(mask, x, y)) row[x] = !row[x];
    }
  }
}

function penaltyScore(modules: Matrix): number {
  const size = modules.length;
  let score = 0;
  // Runs of five or more same-colour modules in rows and columns.
  for (let y = 0; y < size; y += 1) {
    let runColor = false;
    let runLength = 0;
    for (let x = 0; x < size; x += 1) {
      const value = modules[y]?.[x] === true;
      if (value === runColor) {
        runLength += 1;
        if (runLength === 5) score += 3;
        else if (runLength > 5) score += 1;
      } else {
        runColor = value;
        runLength = 1;
      }
    }
  }
  for (let x = 0; x < size; x += 1) {
    let runColor = false;
    let runLength = 0;
    for (let y = 0; y < size; y += 1) {
      const value = modules[y]?.[x] === true;
      if (value === runColor) {
        runLength += 1;
        if (runLength === 5) score += 3;
        else if (runLength > 5) score += 1;
      } else {
        runColor = value;
        runLength = 1;
      }
    }
  }
  // 2x2 blocks of the same colour.
  for (let y = 0; y < size - 1; y += 1) {
    for (let x = 0; x < size - 1; x += 1) {
      const value = modules[y]?.[x];
      if (
        value === modules[y]?.[x + 1] &&
        value === modules[y + 1]?.[x] &&
        value === modules[y + 1]?.[x + 1]
      ) {
        score += 3;
      }
    }
  }
  // Finder-like patterns in rows and columns.
  const finderPatterns = [true, false, true, true, true, false, true, false, false, false, false];
  const reversePattern = finderPatterns.slice().reverse();
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x <= size - 11; x += 1) {
      let matches = true;
      let reverseMatches = true;
      for (let offset = 0; offset < 11; offset += 1) {
        const value = modules[y]?.[x + offset] === true;
        if (value !== finderPatterns[offset]) matches = false;
        if (value !== reversePattern[offset]) reverseMatches = false;
      }
      if (matches || reverseMatches) score += 40;
    }
  }
  for (let x = 0; x < size; x += 1) {
    for (let y = 0; y <= size - 11; y += 1) {
      let matches = true;
      let reverseMatches = true;
      for (let offset = 0; offset < 11; offset += 1) {
        const value = modules[y + offset]?.[x] === true;
        if (value !== finderPatterns[offset]) matches = false;
        if (value !== reversePattern[offset]) reverseMatches = false;
      }
      if (matches || reverseMatches) score += 40;
    }
  }
  // Balance of dark and light modules.
  let darkCount = 0;
  for (const row of modules) {
    for (const value of row) {
      if (value) darkCount += 1;
    }
  }
  const total = size * size;
  const percent = Math.floor((darkCount * 100) / total);
  const deviation = Math.abs(percent - 50);
  score += Math.floor(deviation / 5) * 10;
  return score;
}

export function encodeQr(text: string): Matrix {
  const bytes = new TextEncoder().encode(text);
  const { version, codewords } = encodeCodewords(bytes);
  const base = createMatrix(version);
  drawFunctionPatterns(base, version);
  drawCodewords(base, codewords);

  let bestMask = 0;
  let bestScore = Number.POSITIVE_INFINITY;
  let bestModules: Matrix = base.modules;
  for (let mask = 0; mask < 8; mask += 1) {
    const candidate = createMatrix(version);
    candidate.modules = base.modules.map((row) => row.slice());
    candidate.functions = base.functions.map((row) => row.slice());
    applyMask(candidate, mask);
    drawFormatBits(candidate, mask);
    const score = penaltyScore(candidate.modules);
    if (score < bestScore) {
      bestScore = score;
      bestMask = mask;
      bestModules = candidate.modules;
    }
  }
  const final = createMatrix(version);
  final.modules = bestModules;
  drawFormatBits(final, bestMask);
  return final.modules;
}

export function renderQrSvg(text: string, label: string, sizePx = 172): SVGSVGElement {
  const modules = encodeQr(text);
  const border = 4;
  const dimension = modules.length + border * 2;
  const created = document.createElementNS(SVG_NS, "svg");
  if (!(created instanceof SVGSVGElement)) throw new Error("qr-svg-unavailable");
  const svg: SVGSVGElement = created;
  svg.setAttribute("viewBox", `0 0 ${dimension} ${dimension}`);
  svg.setAttribute("class", "qr-svg");
  svg.setAttribute("role", "img");
  svg.setAttribute("aria-label", label);
  svg.setAttribute("width", String(sizePx));
  svg.setAttribute("height", String(sizePx));
  svg.setAttribute("shape-rendering", "crispEdges");

  const background = document.createElementNS(SVG_NS, "rect");
  background.setAttribute("width", String(dimension));
  background.setAttribute("height", String(dimension));
  background.setAttribute("fill", "#ffffff");
  svg.append(background);

  let pathData = "";
  for (let y = 0; y < modules.length; y += 1) {
    const row = modules[y];
    if (!row) continue;
    for (let x = 0; x < row.length; x += 1) {
      if (row[x] === true) {
        pathData += `M${x + border} ${y + border}h1v1h-1z`;
      }
    }
  }
  const path = document.createElementNS(SVG_NS, "path");
  path.setAttribute("d", pathData);
  path.setAttribute("fill", "#162033");
  svg.append(path);
  return svg;
}
