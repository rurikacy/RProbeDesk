// Run from the repository root with node --test qa/windows-rust/trends.test.mjs
import assert from 'node:assert/strict'
import test from 'node:test'
import {WINDOW_MS, sampleDelay, addSample, scale} from '../../native/desktop/ui/trends.js'

test('sampling is fast on the focused dashboard, slower elsewhere and paused when hidden', () => {
    assert.equal(sampleDelay(true, true, false), 500)
    assert.equal(sampleDelay(false, true, false), 2500)
    assert.equal(sampleDelay(true, false, false), 2500)
    assert.equal(sampleDelay(false, false, false), 2500)
    assert.equal(sampleDelay(true, true, true), null)
    assert.equal(sampleDelay(false, false, true), null)
})

test('the rolling two-minute window follows timestamps across cadence changes and long gaps', () => {
    assert.equal(WINDOW_MS, 120000)
    const history = []
    for (const time of [0, 500, 1000, 3500, 6000, 119999]) addSample(history, {time})
    assert.equal(history.length, 6)
    addSample(history, {time: 121001})
    assert.deepEqual(history.map(p => p.time), [3500, 6000, 119999, 121001])
    addSample(history, {time: 300000})
    assert.deepEqual(history, [{time: 300000}])
})

test('each metric uses its own observed range, skips missing readings and keeps zero', () => {
    const history = [{cpu: 0, load: 2.5}, {cpu: 48, load: null}, {}, {cpu: 30, load: 1.5}]
    const cpu = scale(history, 'cpu')
    const load = scale(history, 'load')
    assert.deepEqual([cpu.min, cpu.max], [0, 48])
    assert.deepEqual([load.min, load.max], [1.5, 2.5])
    assert.equal(load.position(load.min), 0)
    assert.equal(load.position(2), 0.5)
    assert.equal(load.position(load.max), 1)
})

test('constant readings stay centered and absent readings have no range', () => {
    const gpu = scale([{gpu: 31}, {gpu: null}, {gpu: 31}], 'gpu')
    assert.deepEqual([gpu.min, gpu.max], [31, 31])
    assert.equal(gpu.position(31), 0.5)
    for (const history of [[], [{gpu: null}, {}]]) {
        const {min, max} = scale(history, 'gpu')
        assert.deepEqual([min, max], [null, null])
    }
})
