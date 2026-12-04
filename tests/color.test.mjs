import assert from 'node:assert/strict';
import { test } from 'node:test';
import { hexToHsv, hsvToHex, parseHexColor } from '../src/color.ts';

test('custom color accepts three or six hex digits and rejects incomplete or invalid input', () => {
  assert.equal(parseHexColor(' AbC '), '#aabbcc');
  assert.equal(parseHexColor('#386AF1'), '#386af1');
  for (const invalid of ['#ab', '1234', '#zzzzzz', '12345678', '']) {
    assert.equal(parseHexColor(invalid), null);
  }
});

test('the sliders preserve exact hex colors through the conversion', () => {
  for (const hex of ['#000000', '#ffffff', '#a1a1a1', '#ff0000', '#00ff00', '#0000ff', '#347660', '#386af1', '#ff0088']) {
    assert.equal(hsvToHex(hexToHsv(hex)), hex);
  }
  assert.equal(hsvToHex({ hue: 360, saturation: 100, brightness: 100 }), '#ff0000');
  assert.equal(hsvToHex({ hue: 120, saturation: 100, brightness: 50 }), '#008000');
});
