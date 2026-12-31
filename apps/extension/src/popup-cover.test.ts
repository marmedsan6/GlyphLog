import { describe, expect, it } from 'vitest';
import { coverHtml } from './popup-cover';

const BASE = 'https://glyphlog.example/';

function render(html: string): HTMLElement {
  const container = document.createElement('div');
  container.innerHTML = html;
  return container;
}

describe('coverHtml', () => {
  it('no deja que la URL de portada salga del atributo', () => {
    const hostile = 'https://x.invalid/a.png" onerror="window.pwn=1"><a href="https://atacante.example/">x</a>';
    const container = render(coverHtml(hostile, BASE));

    expect(container.children).toHaveLength(1);
    expect(container.querySelector('a')).toBeNull();
    expect(container.querySelector('img')?.getAttribute('onerror')).toBeNull();
    expect(container.querySelector('img')?.getAttribute('src')).toBe(hostile);
  });

  it('completa las rutas de subida y deja las direcciones externas', () => {
    expect(render(coverHtml('/uploads/covers/a.png', BASE)).querySelector('img')?.getAttribute('src'))
      .toBe('https://glyphlog.example/uploads/covers/a.png');
    expect(render(coverHtml('https://cdn.example/a.jpg', BASE)).querySelector('img')?.getAttribute('src'))
      .toBe('https://cdn.example/a.jpg');
    expect(render(coverHtml(undefined, BASE)).querySelector('img')).toBeNull();
  });
});
