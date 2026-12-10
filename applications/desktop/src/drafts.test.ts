import { expect, it } from 'vitest';
import { Drafts, draftLimits, submitShortcut } from './drafts';
it('refuses count, UTF-8 entry and aggregate limits without losing earlier drafts', () => {
  const store = new Drafts<{text:string}>();
  for (let i=0;i<draftLimits.count;i++) store.save(String(i),{text:'Keep '+i});
  expect(() => store.save('overflow',{text:'Extra'})).toThrow();
  expect(store.get('0')).toEqual({text:'Keep 0'});
  store.save('0',{text:'Updated'});
  expect(() => store.save('0',{text:'😀'.repeat(16384)})).toThrow();
  expect(store.get('0')).toEqual({text:'Updated'});
  store.clear();
  for (let i=0;i<4;i++) store.save(String(i),{text:'a'.repeat(65000)});
  expect(() => store.save('next',{text:'a'.repeat(3000)})).toThrow();
  store.delete('0'); store.save('next',{text:'a'.repeat(3000)});
  const retrieved = store.get('next')!; retrieved.text = 'mutated';
  expect(store.get('next')?.text).toHaveLength(3000);
});
it('only submits Ctrl+Enter outside composition', () => {
  expect(submitShortcut(new KeyboardEvent('keydown',{key:'Enter'}),false)).toBe(false);
  expect(submitShortcut(new KeyboardEvent('keydown',{key:'Enter',ctrlKey:true}),false)).toBe(true);
  expect(submitShortcut(new KeyboardEvent('keydown',{key:'Enter',ctrlKey:true,isComposing:true}),false)).toBe(false);
  expect(submitShortcut(new KeyboardEvent('keydown',{key:'Enter',ctrlKey:true}),true)).toBe(false);
  expect(submitShortcut(new KeyboardEvent('keydown',{key:'Enter',ctrlKey:true,keyCode:229}),false)).toBe(false);
});
