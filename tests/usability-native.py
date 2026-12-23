"""Measure rendered settings contrast and text scaling in the packaged WebKit UI."""
import json
import re
from pathlib import Path


def luminance(color):
    values = [float(v) / 255 for v in re.findall(r'[\d.]+', color)[:3]]
    assert len(values) == 3, color
    linear = [v / 12.92 if v <= .04045 else ((v + .055) / 1.055) ** 2.4 for v in values]
    return sum(v * weight for v, weight in zip(linear, (.2126, .7152, .0722)))


def contrast(a, b):
    high, low = sorted((luminance(a), luminance(b)), reverse=True)
    return (high + .05) / (low + .05)


def focus_ring_visible(app):
    app.wait("""(() => {
      const e = document.activeElement, s = getComputedStyle(e), r = e.getBoundingClientRect();
      const width = parseFloat(s.outlineWidth), extent = width + Math.max(0, parseFloat(s.outlineOffset));
      return width > 0 && s.outlineStyle !== 'none' &&
        r.top - extent >= -1 && r.left - extent >= -1 &&
        r.bottom + extent <= innerHeight + 1 && r.right + extent <= innerWidth + 1;
    })()""")


def run(app):
    results = []
    for theme in ('light', 'system', 'dark'):
        app.field('Appearance', theme)
        app.click('Save preferences')
        app.wait(f"document.querySelector('.app').dataset.theme === {json.dumps(theme)} && !document.querySelector('.tabs button:disabled')")
        colors = app.js("""
          return Array.from(document.querySelectorAll('.settings-panel input,.settings-panel select,.settings-panel button')).map(e => {
            const s = getComputedStyle(e);
            return {name:e.labels?.[0]?.textContent || e.textContent, color:s.color, background:s.backgroundColor, border:s.borderTopColor, appearance:s.appearance, select:e.tagName==='SELECT', disabled:e.disabled};
          });
        """)
        for control in colors:
            if control['disabled']: continue
            control['text_contrast'] = contrast(control['color'], control['background'])
            control['border_contrast'] = contrast(control['border'], control['background'])
            assert control['text_contrast'] >= 4.5, control
            assert control['border_contrast'] >= 3 or control['text_contrast'] >= 3 and control['border'] == control['background'], control
            if control['select']: assert control['appearance'] == 'none', control
        results.append({'theme':theme, 'controls':colors})
        app.js("document.querySelector('select').scrollIntoView({block:'center',behavior:'instant'})")
        app.screenshot('settings-contrast-' + theme)
    app.call('POST', '/window/rect', {'width':800, 'height':600})
    app.js("document.documentElement.style.fontSize='200%'")
    app.wait('innerWidth <= 800 && document.documentElement.scrollWidth <= innerWidth + 1')
    assert app.js("return parseFloat(getComputedStyle(document.documentElement).fontSize)") >= 32
    app.js("Array.from(document.querySelectorAll('button')).find(e=>e.textContent==='Save preferences').focus()")
    focus_ring_visible(app)
    app.screenshot('settings-dark-200-percent')
    app.js("document.documentElement.style.fontSize=''")
    app.call('POST', '/window/rect', {'width':1100, 'height':760})
    Path('/tmp/commons-screenshots/settings-contrast.json').write_text(json.dumps(results, indent=2))
