import assert from 'node:assert/strict';
import { test } from 'node:test';
import { JSDOM } from 'jsdom';
import { getOriginStyle, setOriginStyle } from './appearance';

test('appearance selection persists and ignores invalid stored values', () => {
  const dom = new JSDOM('', { url: 'http://localhost' });
  Object.defineProperty(globalThis, 'window', { value: dom.window, configurable: true });
  let changes = 0; dom.window.addEventListener('origin-style-change', () => changes++);
  try {
    assert.equal(getOriginStyle(), 'linear');
    setOriginStyle('liquid'); assert.equal(getOriginStyle(), 'liquid');
    assert.equal(dom.window.localStorage.getItem('origin-interface-style'), 'liquid');
    dom.window.localStorage.setItem('origin-interface-style', 'bogus');
    assert.equal(getOriginStyle(), 'liquid');
    setOriginStyle('linear'); assert.equal(changes, 2);
  } finally { dom.window.close(); Reflect.deleteProperty(globalThis, 'window'); }
});
