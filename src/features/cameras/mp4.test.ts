import { describe, expect, it } from 'vitest';
import { muxMp4, readBoxes } from './mp4';

function u32(buf: Uint8Array, o: number): number {
  return new DataView(buf.buffer, buf.byteOffset, buf.byteLength).getUint32(o);
}

/** Find a box by path (e.g. ['moov', 'trak', 'mdia', 'minf', 'stbl', 'stsz']). */
function find(buf: Uint8Array, path: string[], start = 0, end = buf.length): { offset: number; size: number } | null {
  const [head, ...rest] = path;
  const box = readBoxes(buf, start, end).find((b) => b.type === head);
  if (!box) return null;
  if (!rest.length) return box;
  // stsd and dref hold a count before their child boxes; avc1 has 78 bytes of fields first.
  const skip = head === 'stsd' || head === 'dref' ? 16 : head === 'avc1' ? 86 : 8;
  return find(buf, rest, box.offset + skip, box.offset + box.size);
}

describe('MP4 writer', () => {
  const samples = [
    { data: new Uint8Array([0, 0, 0, 3, 0x65, 1, 2]), key: true },
    { data: new Uint8Array([0, 0, 0, 2, 0x41, 9]), key: false },
    { data: new Uint8Array([0, 0, 0, 1, 0x41]), key: false },
  ];
  const avcC = new Uint8Array([1, 0x64, 0, 0x28, 0xff, 0xe1, 0, 0]);
  const file = muxMp4({ width: 1920, height: 1080, fps: 30, avcC, samples });

  it('writes ftyp, mdat and moov, with the frames in mdat', () => {
    const top = readBoxes(file);
    expect(top.map((b) => b.type)).toEqual(['ftyp', 'mdat', 'moov']);
    expect(top.reduce((s, b) => s + b.size, 0)).toBe(file.length);
    const mdat = top[1];
    expect(mdat.size).toBe(8 + 7 + 6 + 5);
    expect(Array.from(file.subarray(mdat.offset + 8, mdat.offset + 15))).toEqual([0, 0, 0, 3, 0x65, 1, 2]);
  });

  it('describes one video track: size, rate, sample table and key frames', () => {
    const tkhd = find(file, ['moov', 'trak', 'tkhd'])!;
    expect(u32(file, tkhd.offset + tkhd.size - 8)).toBe(1920 << 16);
    expect(u32(file, tkhd.offset + tkhd.size - 4)).toBe(1080 << 16);
    const mdhd = find(file, ['moov', 'trak', 'mdia', 'mdhd'])!;
    expect(u32(file, mdhd.offset + 20)).toBe(90000);
    expect(u32(file, mdhd.offset + 24)).toBe(3 * 3000);
    const stbl = ['moov', 'trak', 'mdia', 'minf', 'stbl'];
    const stts = find(file, [...stbl, 'stts'])!;
    expect([u32(file, stts.offset + 12), u32(file, stts.offset + 16), u32(file, stts.offset + 20)]).toEqual([1, 3, 3000]);
    const stsz = find(file, [...stbl, 'stsz'])!;
    expect([u32(file, stsz.offset + 16), u32(file, stsz.offset + 20), u32(file, stsz.offset + 24), u32(file, stsz.offset + 28)]).toEqual([3, 7, 6, 5]);
    const stss = find(file, [...stbl, 'stss'])!;
    expect([u32(file, stss.offset + 12), u32(file, stss.offset + 16)]).toEqual([1, 1]);
    const stco = find(file, [...stbl, 'stco'])!;
    const mdat = readBoxes(file)[1];
    expect(u32(file, stco.offset + 16)).toBe(mdat.offset + 8);
    const avcCBox = find(file, [...stbl, 'stsd', 'avc1', 'avcC'])!;
    expect(Array.from(file.subarray(avcCBox.offset + 8, avcCBox.offset + avcCBox.size))).toEqual(Array.from(avcC));
  });
});
