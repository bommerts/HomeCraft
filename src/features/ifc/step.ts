// ISO 10303-21 ("STEP physical file") writing and reading, the container
// format of IFC files. The writer numbers entity instances (#1, #2...) and
// encodes values; the parser turns a file into an id -> entity map with
// typed values ($, *, numbers, strings with \X2\ escapes, .ENUMS., #refs,
// nested lists and typed values like IFCLABEL('x')).

/** The "derived" marker (*) of a STEP attribute. */
export const DERIVED: { readonly derived: true } = Object.freeze({ derived: true as const });

export interface StepRef {
  ref: number;
}
export interface StepEnum {
  enum: string;
}
export interface StepTyped {
  type: string;
  value: StepValue;
}
/** An integer written without a decimal point (plain JS numbers are written as REALs). */
export interface StepInt {
  int: number;
}
/** A binary value ("0ABC"). */
export interface StepBinary {
  binary: string;
}

export type StepValue = null | typeof DERIVED | number | string | boolean | StepRef | StepEnum | StepTyped | StepInt | StepBinary | StepValue[];

export const ref = (id: number): StepRef => ({ ref: id });
export const enm = (name: string): StepEnum => ({ enum: name });
export const typed = (type: string, value: StepValue): StepTyped => ({ type, value });
export const int = (n: number): StepInt => ({ int: Math.round(n) + 0 }); // + 0 turns -0 into 0

export const isRef = (v: unknown): v is StepRef => !!v && typeof v === 'object' && typeof (v as StepRef).ref === 'number';
export const isEnum = (v: unknown): v is StepEnum => !!v && typeof v === 'object' && typeof (v as StepEnum).enum === 'string';
export const isTyped = (v: unknown): v is StepTyped => !!v && typeof v === 'object' && typeof (v as StepTyped).type === 'string' && 'value' in (v as object);

// ---------------------------------------------------------------------------
// Writing

/** A REAL as STEP writes it: always with a decimal point ("1.", "0.25", "1.E-05"). */
export function formatReal(x: number): string {
  if (!Number.isFinite(x)) return '0.';
  let v = Math.round(x * 1e9) / 1e9;
  if (Object.is(v, -0) || Math.abs(v) < 1e-12) v = 0;
  let s = String(v);
  if (/e/i.test(s)) {
    // 1e-7 -> 1.E-7, 1.5e+21 -> 1.5E+21
    const [m, e] = s.toLowerCase().split('e');
    return `${m.includes('.') ? m : `${m}.`}E${e}`;
  }
  if (!s.includes('.')) s += '.';
  return s;
}

const hex = (n: number, digits: number): string => n.toString(16).toUpperCase().padStart(digits, '0');

/** A STEP string literal with quotes; non-ASCII text uses \X2\ (and \X4\ beyond the BMP). */
export function encodeString(s: string): string {
  let out = "'";
  let run = '';
  const flush = (): void => {
    if (run) out += `\\X2\\${run}\\X0\\`;
    run = '';
  };
  for (const ch of s) {
    const cp = ch.codePointAt(0)!;
    if (cp >= 32 && cp <= 126) {
      flush();
      if (ch === "'") out += "''";
      else if (ch === '\\') out += '\\\\';
      else out += ch;
    } else if (cp <= 0xffff) {
      run += hex(cp, 4);
    } else {
      flush();
      out += `\\X4\\${hex(cp, 8)}\\X0\\`;
    }
  }
  flush();
  return `${out}'`;
}

export function formatValue(v: StepValue): string {
  if (v === null || v === undefined) return '$';
  if (v === DERIVED) return '*';
  if (typeof v === 'number') return formatReal(v);
  if (typeof v === 'string') return encodeString(v);
  if (typeof v === 'boolean') return v ? '.T.' : '.F.';
  if (Array.isArray(v)) return `(${v.map(formatValue).join(',')})`;
  if ('ref' in v) return `#${v.ref}`;
  if ('enum' in v) return `.${v.enum}.`;
  if ('int' in v) return String(v.int);
  if ('binary' in v) return `"${v.binary}"`;
  if ('type' in v) return `${v.type}(${formatValue(v.value)})`;
  return '$';
}

export interface StepHeader {
  description: string[];
  name: string;
  timeStamp: string;
  author: string[];
  organization: string[];
  preprocessor: string;
  originatingSystem: string;
  authorization: string;
  schema: string;
}

/** Collects entity instances and writes the file. */
export class StepWriter {
  private lines: string[] = [];
  private next = 1;

  /** Add an instance; returns its reference. */
  add(type: string, ...args: StepValue[]): StepRef {
    const id = this.next++;
    this.lines.push(`#${id}=${type.toUpperCase()}(${args.map(formatValue).join(',')});`);
    return { ref: id };
  }

  get count(): number {
    return this.next - 1;
  }

  toString(h: StepHeader): string {
    const header = [
      'ISO-10303-21;',
      'HEADER;',
      `FILE_DESCRIPTION(${formatValue(h.description)},'2;1');`,
      `FILE_NAME(${[h.name, h.timeStamp].map(encodeString).join(',')},${formatValue(h.author)},${formatValue(h.organization)},${[
        h.preprocessor,
        h.originatingSystem,
        h.authorization,
      ]
        .map(encodeString)
        .join(',')});`,
      `FILE_SCHEMA((${encodeString(h.schema)}));`,
      'ENDSEC;',
      'DATA;',
    ];
    return [...header, ...this.lines, 'ENDSEC;', 'END-ISO-10303-21;', ''].join('\n');
  }
}

// ---------------------------------------------------------------------------
// Reading

export interface StepEntity {
  id: number;
  /** Upper-case entity name, e.g. "IFCWALL". Complex instances get "(COMPLEX)". */
  type: string;
  args: StepValue[];
  /** Parts of a complex instance (#1=(A(...)B(...));). */
  parts?: { type: string; args: StepValue[] }[];
}

export interface StepFile {
  header: { type: string; args: StepValue[] }[];
  entities: Map<number, StepEntity>;
  /** First schema in FILE_SCHEMA, upper-case ("IFC4", "IFC2X3", "IFC4X3_ADD2"). */
  schema: string;
}

/** Decode the backslash escapes inside a STEP string (the quotes and '' are already handled). */
export function decodeString(raw: string): string {
  if (!raw.includes('\\')) return raw;
  let out = '';
  let i = 0;
  const n = raw.length;
  while (i < n) {
    const ch = raw[i];
    if (ch !== '\\') {
      out += ch;
      i++;
      continue;
    }
    if (raw.startsWith('\\\\', i)) {
      out += '\\';
      i += 2;
    } else if (raw.startsWith('\\X2\\', i) || raw.startsWith('\\X4\\', i)) {
      const width = raw[i + 2] === '2' ? 4 : 8;
      const end = raw.indexOf('\\X0\\', i + 4);
      const body = raw.slice(i + 4, end < 0 ? n : end);
      if (width === 4) {
        const units: number[] = [];
        for (let k = 0; k + 4 <= body.length; k += 4) {
          const u = parseInt(body.slice(k, k + 4), 16);
          if (Number.isFinite(u)) units.push(u);
        }
        for (let off = 0; off < units.length; off += 8192) {
          out += String.fromCharCode(...units.slice(off, off + 8192));
        }
      } else {
        for (let k = 0; k + 8 <= body.length; k += 8) {
          const cp = parseInt(body.slice(k, k + 8), 16);
          out += Number.isInteger(cp) && cp >= 0 && cp <= 0x10ffff ? String.fromCodePoint(cp) : '\uFFFD';
        }
      }
      i = end < 0 ? n : end + 4;
    } else if (raw.startsWith('\\X\\', i)) {
      out += String.fromCharCode(parseInt(raw.slice(i + 3, i + 5), 16));
      i += 5;
    } else if (raw.startsWith('\\S\\', i)) {
      out += String.fromCharCode(raw.charCodeAt(i + 3) + 128);
      i += 4;
    } else if (/^\\P[A-I]\\/.test(raw.slice(i, i + 4))) {
      i += 4;
    } else {
      out += '\\';
      i++;
    }
  }
  return out;
}

class StepSyntaxError extends Error {}

class Scanner {
  i = 0;
  constructor(readonly s: string) {}

  fail(msg: string): never {
    const line = this.s.slice(0, this.i).split('\n').length;
    throw new StepSyntaxError(`IFC file, line ${line}: ${msg}`);
  }

  ws(): void {
    const s = this.s;
    for (;;) {
      const c = s.charCodeAt(this.i);
      if (c === 32 || c === 10 || c === 13 || c === 9) this.i++;
      else if (c === 47 && s.charCodeAt(this.i + 1) === 42) {
        const end = s.indexOf('*/', this.i + 2);
        this.i = end < 0 ? s.length : end + 2;
      } else return;
    }
  }

  expect(ch: string): void {
    this.ws();
    if (this.s[this.i] !== ch) this.fail(`expected "${ch}" but found "${this.s.slice(this.i, this.i + 12)}"`);
    this.i++;
  }

  keyword(): string {
    const s = this.s;
    const start = this.i;
    for (;;) {
      const c = s.charCodeAt(this.i);
      // A-Z a-z 0-9 _ -
      if ((c >= 65 && c <= 90) || (c >= 97 && c <= 122) || (c >= 48 && c <= 57) || c === 95 || c === 45) this.i++;
      else break;
    }
    return s.slice(start, this.i);
  }

  value(): StepValue {
    this.ws();
    const s = this.s;
    const c = s[this.i];
    switch (c) {
      case '$':
        this.i++;
        return null;
      case '*':
        this.i++;
        return DERIVED;
      case '#': {
        this.i++;
        const start = this.i;
        while (s.charCodeAt(this.i) >= 48 && s.charCodeAt(this.i) <= 57) this.i++;
        if (start === this.i) this.fail('bad reference');
        return { ref: Number(s.slice(start, this.i)) };
      }
      case "'":
        return this.string();
      case '"': {
        const end = s.indexOf('"', this.i + 1);
        if (end < 0) this.fail('unterminated binary');
        const binary = s.slice(this.i + 1, end);
        this.i = end + 1;
        return { binary };
      }
      case '(':
        return this.list();
      case '.': {
        if (/[0-9]/.test(s[this.i + 1] ?? '')) return this.number();
        const end = s.indexOf('.', this.i + 1);
        if (end < 0) this.fail('unterminated enumeration');
        const name = s.slice(this.i + 1, end).trim().toUpperCase();
        this.i = end + 1;
        return { enum: name };
      }
      default: {
        if (c === '-' || c === '+' || (c >= '0' && c <= '9')) return this.number();
        if (/[A-Za-z_]/.test(c ?? '')) {
          const type = this.keyword().toUpperCase();
          const inner = this.list();
          return { type, value: inner.length === 1 ? inner[0] : inner };
        }
        return this.fail(`unexpected "${s.slice(this.i, this.i + 12)}"`);
      }
    }
  }

  number(): number {
    const s = this.s;
    const start = this.i;
    if (s[this.i] === '-' || s[this.i] === '+') this.i++;
    while (/[0-9.]/.test(s[this.i] ?? '')) this.i++;
    if (s[this.i] === 'E' || s[this.i] === 'e') {
      this.i++;
      if (s[this.i] === '-' || s[this.i] === '+') this.i++;
      while (/[0-9]/.test(s[this.i] ?? '')) this.i++;
    }
    const v = Number(s.slice(start, this.i).replace(/\.(?=[Ee]|$)/, ''));
    if (!Number.isFinite(v)) this.fail(`bad number "${s.slice(start, this.i)}"`);
    return v;
  }

  string(): string {
    const s = this.s;
    let j = this.i + 1;
    let out = '';
    let from = j;
    for (;;) {
      const k = s.indexOf("'", j);
      if (k < 0) this.fail('unterminated string');
      if (s[k + 1] === "'") {
        out += s.slice(from, k + 1);
        j = k + 2;
        from = j;
        continue;
      }
      out += s.slice(from, k);
      this.i = k + 1;
      return decodeString(out);
    }
  }

  list(): StepValue[] {
    this.expect('(');
    const out: StepValue[] = [];
    this.ws();
    if (this.s[this.i] === ')') {
      this.i++;
      return out;
    }
    for (;;) {
      out.push(this.value());
      this.ws();
      const c = this.s[this.i];
      if (c === ',') {
        this.i++;
        continue;
      }
      if (c === ')') {
        this.i++;
        return out;
      }
      this.fail(`expected "," or ")" but found "${this.s.slice(this.i, this.i + 12)}"`);
    }
  }
}

/** Parse a STEP physical file. Throws an Error with a line number on malformed input. */
export function parseStep(text: string): StepFile {
  const sc = new Scanner(text);
  const header: StepFile['header'] = [];
  const entities = new Map<number, StepEntity>();
  let section: 'none' | 'header' | 'data' = 'none';
  let sawMagic = false;
  for (;;) {
    sc.ws();
    if (sc.i >= text.length) break;
    const c = text[sc.i];
    if (c === '#') {
      if (section !== 'data') sc.fail('entity outside the DATA section');
      sc.i++;
      const start = sc.i;
      while (/[0-9]/.test(text[sc.i] ?? '')) sc.i++;
      const id = Number(text.slice(start, sc.i));
      sc.expect('=');
      sc.ws();
      if (text[sc.i] === '(') {
        // Complex instance: (A(...) B(...))
        sc.i++;
        const parts: { type: string; args: StepValue[] }[] = [];
        for (;;) {
          sc.ws();
          if (text[sc.i] === ')') {
            sc.i++;
            break;
          }
          const type = sc.keyword().toUpperCase();
          if (!type) sc.fail('bad complex instance');
          parts.push({ type, args: sc.list() });
        }
        entities.set(id, { id, type: '(COMPLEX)', args: [], parts });
      } else {
        const type = sc.keyword().toUpperCase();
        if (!type) sc.fail('missing entity type');
        entities.set(id, { id, type, args: sc.list() });
      }
      sc.expect(';');
      continue;
    }
    const kw = sc.keyword().toUpperCase();
    if (!kw) sc.fail(`unexpected "${text.slice(sc.i, sc.i + 12)}"`);
    sc.ws();
    if (text[sc.i] === '(') {
      const args = sc.list();
      if (section === 'header') header.push({ type: kw, args });
      sc.expect(';');
      continue;
    }
    sc.expect(';');
    if (kw === 'ISO-10303-21') sawMagic = true;
    else if (kw === 'HEADER') section = 'header';
    else if (kw === 'DATA') section = 'data';
    else if (kw === 'ENDSEC') section = 'none';
    else if (kw === 'END-ISO-10303-21') break;
  }
  if (!sawMagic) throw new Error('This is not an IFC (STEP) file: the ISO-10303-21 header is missing.');
  const fs = header.find((h) => h.type === 'FILE_SCHEMA');
  const list = fs && Array.isArray(fs.args[0]) ? (fs.args[0] as StepValue[]) : [];
  const schema = typeof list[0] === 'string' ? list[0].toUpperCase() : '';
  return { header, entities, schema };
}
