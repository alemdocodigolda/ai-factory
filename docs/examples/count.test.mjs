import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as catalog from '../src/catalog.mjs';
test('counts distinct nonempty names without changing inputs', () => {
  const values = Object.freeze([{name:' a '},{name:'a'}, {name:'A'}, {name:'  '}]);
  assert.equal(catalog.countNames(values), 2);
  assert.equal(catalog.countNames([]), 0);
});
