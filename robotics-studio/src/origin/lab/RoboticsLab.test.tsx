// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: robotics lab interaction tests
// @purpose: check model validation and research navigation without hardware
// @timestamp: 2026-12-06
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { JSDOM } from 'jsdom';
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { DEFAULT_LINK, GeometryType, type RobotData } from '@/types';
import RoboticsLab from './RoboticsLab';

test('lab rejects unsupported robot geometry, changes tabs, and closes with escape', async () => {
  Object.defineProperty(globalThis, 'IS_REACT_ACT_ENVIRONMENT', { configurable: true, value: true });
  const dom = new JSDOM('<!doctype html><html><body><div id="root"></div></body></html>', { url: 'http://localhost/' });
  Object.defineProperty(globalThis, 'window', { configurable: true, value: dom.window });
  Object.defineProperty(globalThis, 'document', { configurable: true, value: dom.window.document });
  const link = { ...structuredClone(DEFAULT_LINK), id: 'base', name: 'base', collision: { ...structuredClone(DEFAULT_LINK.collision), type: GeometryType.SDF } };
  const robot: RobotData = { name: 'draft', rootLinkId: 'base', links: { base: link }, joints: {} };
  let closed = false;
  const root = createRoot(dom.window.document.getElementById('root')!);
  const button = (label: string) => Array.from(dom.window.document.querySelectorAll('button')).find((element) => element.textContent === label)!;
  try {
    await act(async () => { root.render(createElement(RoboticsLab, { robot, onClose: () => { closed = true; } })); });
    assert.match(dom.window.document.body.textContent!, /3D robot contact simulator/);
    await act(async () => { button('Prepare current robot').click(); });
    for (let i = 0; i < 100 && !dom.window.document.querySelector('[role=alert]'); i++) {
      await act(async () => { await new Promise((resolve) => setTimeout(resolve, 5)); });
    }
    assert.match(dom.window.document.body.textContent!, /Unsupported or invalid collision geometry/);
    await act(async () => { button('design').click(); });
    assert.match(dom.window.document.body.textContent!, /Model input checks/);
    await act(async () => { button('rules').click(); });
    assert.match(dom.window.document.body.textContent!, /No automated scoring/);
    await act(async () => { button('tools').click(); });
    assert.match(dom.window.document.body.textContent!, /Browser coding workspace/);
    dom.window.dispatchEvent(new dom.window.KeyboardEvent('keydown', { key: 'Escape' }));
    assert.equal(closed, true);
  } finally {
    await act(async () => { root.unmount(); }); dom.window.close();
    Reflect.deleteProperty(globalThis, 'IS_REACT_ACT_ENVIRONMENT');
  }
});
