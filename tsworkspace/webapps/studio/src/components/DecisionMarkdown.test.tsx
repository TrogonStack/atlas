import { cleanup, render } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { DecisionMarkdown } from './DecisionMarkdown';

function mount(text: string) {
  return render(<DecisionMarkdown>{text}</DecisionMarkdown>).container;
}

describe('DecisionMarkdown', () => {
  afterEach(cleanup);

  it('renders Markdown structure synchronously', () => {
    const root = mount(
      [
        '# Title',
        '',
        'Some **bold** and `code`.',
        '',
        '- one',
        '- two',
        '',
        '| a | b |',
        '|---|---|',
        '| 1 | 2 |',
      ].join('\n'),
    );
    expect(root.querySelector('h1')?.textContent).toBe('Title');
    expect(root.querySelector('strong')?.textContent).toBe('bold');
    expect(root.querySelectorAll('li')).toHaveLength(2);
    expect(root.querySelector('table td')?.textContent).toBe('1');
    expect(root.querySelector('code')?.textContent).toBe('code');
  });

  it('keeps plain paragraphs as paragraphs', () => {
    const root = mount('First paragraph.\n\nSecond paragraph.');
    expect([...root.querySelectorAll('p')].map((p) => p.textContent)).toEqual([
      'First paragraph.',
      'Second paragraph.',
    ]);
  });

  it('omits raw HTML instead of creating elements', () => {
    const root = mount(
      [
        'before',
        '',
        '<script>window.__pwned = true</script>',
        '',
        '<img src=x onerror="window.__pwned = true">',
        '',
        '<iframe src="https://evil.example"></iframe>',
        '',
        'after',
      ].join('\n'),
    );
    expect(root.querySelector('script, img, iframe, [onerror]')).toBeNull();
    expect(root.textContent).toContain('before');
    expect(root.textContent).toContain('after');
    expect((window as unknown as { __pwned?: boolean }).__pwned).toBeUndefined();
  });

  it('gives unsafe link targets no href', () => {
    const root = mount('[js](javascript:alert(1)) [data](data:text/html,hi) [vb](vbscript:x)');
    expect(root.querySelector('a[href]')).toBeNull();
    expect(root.textContent).toContain('js');
    expect(root.textContent).toContain('data');
  });

  it('opens external links safely and leaves relative links in place', () => {
    const root = mount('[out](https://example.com/a) [in](/decisions/platform/adr/0001)');
    const [external, internal] = [...root.querySelectorAll('a')];
    expect(external.getAttribute('href')).toBe('https://example.com/a');
    expect(external.getAttribute('rel')).toBe('noopener noreferrer');
    expect(external.getAttribute('target')).toBe('_blank');
    expect(internal.getAttribute('href')).toBe('/decisions/platform/adr/0001');
    expect(internal.hasAttribute('target')).toBe(false);
  });

  it('gives protocol-relative link targets no href', () => {
    const anchor = mount('[out](//example.com/a)').querySelector('a');
    expect(anchor?.textContent).toBe('out');
    expect(anchor?.hasAttribute('href')).toBe(false);
  });

  it('never renders an image element and shows the alt text instead', () => {
    const root = mount('![diagram of "A"](https://example.com/x.png) ![](data:image/png;base64,AAAA)');
    expect(root.querySelector('img')).toBeNull();
    expect(root.textContent).toContain('[image: diagram of "A"]');
  });

  it('shows code blocks without copy or download controls', () => {
    const root = mount('```js\nlet a = 1;\n```');
    expect(root.querySelector('pre')?.textContent).toContain('let a = 1;');
    expect(root.querySelector('button')).toBeNull();
  });
});
