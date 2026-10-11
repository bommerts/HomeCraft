import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { isInterfaceTheme, resolveTheme } from './theme';

describe('interface theme (Preferences > Appearance)', () => {
  it('resolves Use System / Force Light / Force Dark', () => {
    expect(resolveTheme('system', true)).toBe('dark');
    expect(resolveTheme('system', false)).toBe('light');
    expect(resolveTheme('light', true)).toBe('light');
    expect(resolveTheme('dark', false)).toBe('dark');
    expect(isInterfaceTheme('dark')).toBe(true);
    expect(isInterfaceTheme('custom')).toBe(false);
  });

  it('defines every Chief token for light and dark', () => {
    const css = readFileSync(fileURLToPath(new URL('./theme.css', import.meta.url)), 'utf8');
    const block = (selector: string): string => {
      const i = css.indexOf(`${selector} {`);
      expect(i, selector).toBeGreaterThanOrEqual(0);
      return css.slice(i, css.indexOf('\n}', i));
    };
    const light = block(':root');
    const dark = block(":root[data-theme='dark']");
    const system = block(":root:not([data-theme='light'])");
    const chrome = ['--chrome', '--chrome-raised', '--chrome-border', '--text', '--text-muted', '--hover', '--pressed', '--accent', '--tab-active', '--tab-inactive', '--menu-bg'];
    for (const t of chrome) {
      expect(light, t).toContain(`${t}:`);
      expect(dark, t).toContain(`${t}:`);
      expect(system, t).toContain(`${t}:`);
    }
    // The tokens features already use stay defined.
    for (const t of ['--bg', '--panel', '--panel-2', '--line', '--line-2', '--muted', '--accent-soft', '--accent-line', '--danger', '--success', '--shadow']) {
      expect(light, t).toContain(`${t}:`);
    }
    // View colours (plan background) are not part of the interface theme.
    expect(light).toContain('--plan-bg: #ffffff');
    expect(dark).not.toContain('--plan-bg');
  });
});
