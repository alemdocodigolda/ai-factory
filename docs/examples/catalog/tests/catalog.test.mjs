import {test} from 'node:test';
import assert from 'node:assert/strict';
import {names} from '../src/catalog.mjs';
test('preserves order', () => assert.deepEqual(names([{name:'B'}, {name:'A'}]), ['B', 'A']));
