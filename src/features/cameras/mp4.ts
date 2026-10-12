// A minimal MP4 (ISO BMFF) writer for H.264 video: the encoded frames from
// WebCodecs' VideoEncoder go into one mdat, followed by a moov describing a
// single video track (ftyp, mdat, moov; one chunk; constant frame rate).
// Pure byte work, so it is unit-tested without a browser.

export interface Mp4Sample {
  /** One encoded frame in AVC (length-prefixed NAL units) format. */
  data: Uint8Array;
  /** A sync (key) frame. */
  key: boolean;
}

export interface Mp4Options {
  width: number;
  height: number;
  /** Frames per second (constant). */
  fps: number;
  /** The avcC record (VideoEncoder's decoderConfig.description). */
  avcC: Uint8Array;
  samples: Mp4Sample[];
}

/** Media timescale: 90 kHz divides evenly by 24, 25, 30, 50 and 60 fps. */
const TIMESCALE = 90000;

class Writer {
  private parts: Uint8Array[] = [];
  length = 0;

  bytes(b: Uint8Array | number[]): void {
    const u = b instanceof Uint8Array ? b : Uint8Array.from(b);
    this.parts.push(u);
    this.length += u.length;
  }
  u8(n: number): void {
    this.bytes([n & 0xff]);
  }
  u16(n: number): void {
    this.bytes([(n >>> 8) & 0xff, n & 0xff]);
  }
  u32(n: number): void {
    this.bytes([(n >>> 24) & 0xff, (n >>> 16) & 0xff, (n >>> 8) & 0xff, n & 0xff]);
  }
  str(s: string): void {
    this.bytes(Array.from(s, (c) => c.charCodeAt(0) & 0xff));
  }
  zeros(n: number): void {
    this.bytes(new Uint8Array(n));
  }
  done(): Uint8Array {
    const out = new Uint8Array(this.length);
    let o = 0;
    for (const p of this.parts) {
      out.set(p, o);
      o += p.length;
    }
    return out;
  }
}

/** A box: 32-bit size, 4-character type, then its content. */
function box(type: string, ...content: Uint8Array[]): Uint8Array {
  const w = new Writer();
  const size = 8 + content.reduce((s, c) => s + c.length, 0);
  w.u32(size);
  w.str(type);
  for (const c of content) w.bytes(c);
  return w.done();
}

/** A full box: a box whose content starts with a version byte and 24 bits of flags. */
function fullBox(type: string, version: number, flags: number, body: (w: Writer) => void): Uint8Array {
  const w = new Writer();
  w.u8(version);
  w.bytes([(flags >>> 16) & 0xff, (flags >>> 8) & 0xff, flags & 0xff]);
  body(w);
  return box(type, w.done());
}

function data(body: (w: Writer) => void): Uint8Array {
  const w = new Writer();
  body(w);
  return w.done();
}

const MATRIX = [0x00010000, 0, 0, 0, 0x00010000, 0, 0, 0, 0x40000000];

/** Build the .mp4 file. */
export function muxMp4(opts: Mp4Options): Uint8Array {
  const { width, height, samples } = opts;
  const fps = Math.max(1, Math.round(opts.fps));
  const delta = Math.round(TIMESCALE / fps);
  const mediaDuration = delta * samples.length;
  const movieDuration = Math.round((samples.length * 1000) / fps);

  const ftyp = box(
    'ftyp',
    data((w) => {
      w.str('isom');
      w.u32(0x200);
      for (const b of ['isom', 'iso2', 'avc1', 'mp41']) w.str(b);
    }),
  );
  const payload = samples.reduce((s, x) => s + x.data.length, 0);
  const mdatHeader = data((w) => {
    w.u32(8 + payload);
    w.str('mdat');
  });
  const chunkOffset = ftyp.length + mdatHeader.length;

  const mvhd = fullBox('mvhd', 0, 0, (w) => {
    w.u32(0); // creation time
    w.u32(0); // modification time
    w.u32(1000); // timescale
    w.u32(movieDuration);
    w.u32(0x00010000); // rate 1.0
    w.u16(0x0100); // volume 1.0
    w.zeros(10);
    for (const m of MATRIX) w.u32(m);
    w.zeros(24); // pre_defined
    w.u32(2); // next track id
  });
  const tkhd = fullBox('tkhd', 0, 3, (w) => {
    w.u32(0);
    w.u32(0);
    w.u32(1); // track id
    w.u32(0);
    w.u32(movieDuration);
    w.zeros(8);
    w.u16(0); // layer
    w.u16(0); // alternate group
    w.u16(0); // volume (video)
    w.u16(0);
    for (const m of MATRIX) w.u32(m);
    w.u32(width << 16);
    w.u32(height << 16);
  });
  const mdhd = fullBox('mdhd', 0, 0, (w) => {
    w.u32(0);
    w.u32(0);
    w.u32(TIMESCALE);
    w.u32(mediaDuration);
    w.u16(0x55c4); // language "und"
    w.u16(0);
  });
  const hdlr = fullBox('hdlr', 0, 0, (w) => {
    w.u32(0);
    w.str('vide');
    w.zeros(12);
    w.str('VideoHandler');
    w.u8(0);
  });
  const vmhd = fullBox('vmhd', 0, 1, (w) => w.zeros(8));
  const dinf = box('dinf', fullBox('dref', 0, 0, (w) => {
    w.u32(1);
    w.bytes(fullBox('url ', 0, 1, () => {}));
  }));
  const avc1 = box(
    'avc1',
    data((w) => {
      w.zeros(6);
      w.u16(1); // data reference index
      w.zeros(16); // pre_defined, reserved
      w.u16(width);
      w.u16(height);
      w.u32(0x00480000); // 72 dpi
      w.u32(0x00480000);
      w.u32(0);
      w.u16(1); // frame count
      w.zeros(32); // compressor name
      w.u16(0x0018); // depth
      w.u16(0xffff); // pre_defined -1
    }),
    box('avcC', opts.avcC),
  );
  const stsd = fullBox('stsd', 0, 0, (w) => {
    w.u32(1);
    w.bytes(avc1);
  });
  const stts = fullBox('stts', 0, 0, (w) => {
    w.u32(1);
    w.u32(samples.length);
    w.u32(delta);
  });
  const keys = samples.map((s, i) => (s.key ? i + 1 : 0)).filter((n) => n > 0);
  const stss = fullBox('stss', 0, 0, (w) => {
    w.u32(keys.length);
    for (const k of keys) w.u32(k);
  });
  const stsc = fullBox('stsc', 0, 0, (w) => {
    w.u32(1);
    w.u32(1); // first chunk
    w.u32(samples.length); // samples per chunk
    w.u32(1); // sample description index
  });
  const stsz = fullBox('stsz', 0, 0, (w) => {
    w.u32(0);
    w.u32(samples.length);
    for (const s of samples) w.u32(s.data.length);
  });
  const stco = fullBox('stco', 0, 0, (w) => {
    w.u32(1);
    w.u32(chunkOffset);
  });
  const stbl = box('stbl', stsd, stts, stss, stsc, stsz, stco);
  const minf = box('minf', vmhd, dinf, stbl);
  const mdia = box('mdia', mdhd, hdlr, minf);
  const trak = box('trak', tkhd, mdia);
  const moov = box('moov', mvhd, trak);

  const out = new Writer();
  out.bytes(ftyp);
  out.bytes(mdatHeader);
  for (const s of samples) out.bytes(s.data);
  out.bytes(moov);
  return out.done();
}

/** The boxes in a byte range (type, offset and size), for tests and checks. */
export function readBoxes(buf: Uint8Array, start = 0, end = buf.length): { type: string; offset: number; size: number }[] {
  const out: { type: string; offset: number; size: number }[] = [];
  const view = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
  let o = start;
  while (o + 8 <= end) {
    const size = view.getUint32(o);
    const type = String.fromCharCode(buf[o + 4], buf[o + 5], buf[o + 6], buf[o + 7]);
    if (size < 8 || o + size > end) break;
    out.push({ type, offset: o, size });
    o += size;
  }
  return out;
}
