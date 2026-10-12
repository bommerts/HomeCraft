// On Windows, WebGL runs through ANGLE's Direct3D shader compiler, which
// reports harmless HLSL warnings ("X4000: use of potentially uninitialized
// variable") for the path tracer, wide-line and post-processing shaders.
// three.js prints every non-empty program log as a console warning; these
// say nothing actionable, so they are dropped. Any other log (or an error)
// still reaches the console.

const PREFIX = 'THREE.WebGLProgram: Program Info Log:';

/** True when every line of a shader program log is a benign Direct3D compiler warning. */
export function isBenignProgramLog(log: string): boolean {
  const lines = log
    .split(/\r?\n/)
    .map((s) => s.trim())
    .filter(Boolean);
  return lines.length > 0 && lines.every((l) => /\bwarning X(3557|3570|3571|4000|4008|4121)\b/.test(l));
}

let installed = false;

/** Filter benign shader compiler warnings out of console.warn (once per page). */
export function quietBenignShaderWarnings(): void {
  if (installed || typeof console === 'undefined') return;
  installed = true;
  const next = console.warn.bind(console);
  console.warn = (...args: unknown[]): void => {
    if (args[0] === PREFIX && typeof args[1] === 'string' && isBenignProgramLog(args[1])) return;
    next(...args);
  };
}
