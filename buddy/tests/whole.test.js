// A page with one mistake in one file does not start at all. So every file is read the way a browser
// reads it, and every name it takes from another file has to be there.
import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';

const root = new URL('../../', import.meta.url);

for (const app of ['buddy', 'get', 'monitor', 'paper', 'play', 'settings', 'store', 'turn', 'vault']) {
  const ui = new URL(`${app}/ui/`, root);
  if (!existsSync(ui)) continue;
  const files = new Map(readdirSync(ui).filter((f) => f.endsWith('.js')).map((f) => [f, readFileSync(new URL(f, ui), 'utf8')]));
  const own = [...files].filter(([, text]) => /^(?:import|export) /m.test(text));

  test(`every file of ${app} can be read`, () => {
    for (const [name, text] of own) {
      const { status, stderr } = spawnSync(process.execPath, ['--input-type=module', '--check', '-'], { input: text, encoding: 'utf8' });
      assert.equal(status, 0, `${app}/ui/${name}: ${stderr}`);
    }
  });

  test(`every name ${app} takes is there`, () => {
    for (const [name, text] of own) {
      for (const [, names, from] of text.matchAll(/^import \{([^}]+)\} from '\.\/([^']+)'/gm)) {
        const there = files.get(from);
        if (!there) {
          // Some share a file with another app. Then their program hands it out.
          assert.ok(readFileSync(new URL(`${app}/src/main.rs`, root), 'utf8').includes(`"${from}"`), `${app}/ui/${name} takes from ${from}, which does not exist`);
          continue;
        }
        for (const one of names.split(',').map((n) => n.trim().split(' as ')[0]).filter(Boolean).map((n) => n.replaceAll('$', '\\$'))) {
          const made = new RegExp(`^export (?:async )?(?:function\\*?|const|let|class) ${one}(?![\\w$])`, 'm').test(there)
            || [...there.matchAll(/^export (?:const|let) (.+)/gm)].some((m) => new RegExp(`(?<![\\w$])${one} =`).test(m[1]))
            || [...there.matchAll(/^export \{([^}]+)\}/gm)].some((m) => m[1].split(',').some((n) => n.trim().split(' as ').pop() === one));
          assert.ok(made, `${app}/ui/${name} takes ${one} from ${from}, which has none`);
        }
      }
    }
  });
}
