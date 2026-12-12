// Board outcome marks derived from the loaded model. Studio does not invent
// a second model: exclusive command outcomes come from slice scenarios and
// swimlane transitions, terminals come from a lifecycle row with an empty
// `next`, and a scenario overlay names the given, when and then entities the
// scenario already declares.

import {
  asId,
  type Entity,
  latestSliceBySlug,
  type Model,
  type ScenarioView,
  type SliceView,
  slugKey,
  versionOf,
} from './model';

export interface ForkMark {
  /** 1-based position among this command's exclusive outcomes. */
  index: number;
  of: number;
}

export interface BoardOutcomes {
  /** Event slugKey → fork mark. */
  forks: Map<string, ForkMark>;
  /** Command slugKeys that emit exclusive outcomes. */
  forkCommands: Set<string>;
  /** Event slugKeys whose lifecycle row has an empty `next`. */
  terminals: Set<string>;
}

function latestBySlug(entities: readonly Entity[]): Entity[] {
  const out = new Map<string, Entity>();
  for (const e of entities) {
    const k = slugKey(e.kind, e.id);
    const prev = out.get(k);
    if (!prev || versionOf(e.id) > versionOf(prev.id)) out.set(k, e);
  }
  return [...out.values()];
}

function pairKey(a: string, b: string): string {
  return a < b ? `${a}\0${b}` : `${b}\0${a}`;
}

function exclusiveSiblingPairs(model: Model): Set<string> {
  const pairs = new Set<string>();
  for (const lane of latestBySlug(model.swimlanes)) {
    const rows = Array.isArray(lane.raw.transitions) ? (lane.raw.transitions as Record<string, unknown>[]) : [];
    for (const t of rows) {
      const next = Array.isArray(t.next) ? (t.next as Record<string, unknown>[]) : [];
      const keys: string[] = [];
      for (const n of next) {
        const id = (n.event as { id?: unknown } | undefined)?.id;
        if (id) keys.push(slugKey('event', asId(id)));
      }
      for (let i = 0; i < keys.length; i++) {
        for (let j = i + 1; j < keys.length; j++) pairs.add(pairKey(keys[i], keys[j]));
      }
    }
  }
  return pairs;
}

function clusterCoEmitted(slice: SliceView, keys: readonly string[]): string[][] {
  const parent = new Map(keys.map((k) => [k, k]));
  const find = (key: string): string => {
    const next = parent.get(key) ?? key;
    if (next !== key) {
      const root = find(next);
      parent.set(key, root);
      return root;
    }
    return next;
  };
  const union = (a: string, b: string) => {
    const rootA = find(a);
    const rootB = find(b);
    if (rootA !== rootB) parent.set(rootA, rootB);
  };
  const wanted = new Set(keys);
  for (const scenario of slice.scenarios) {
    const emitted = scenario.thenEmits.map((e) => slugKey('event', e.id)).filter((k) => wanted.has(k));
    for (let i = 1; i < emitted.length; i++) {
      const first = emitted[0];
      const next = emitted[i];
      if (first && next) union(first, next);
    }
  }
  const groups = new Map<string, string[]>();
  for (const key of keys) {
    const root = find(key);
    const group = groups.get(root);
    if (group) group.push(key);
    else groups.set(root, [key]);
  }
  return [...groups.values()];
}

function exclusiveByScenario(slice: SliceView, a: string, b: string): boolean {
  let sawA = false;
  let sawB = false;
  let together = false;
  for (const s of slice.scenarios) {
    const keys = new Set(s.thenEmits.map((e) => slugKey('event', e.id)));
    const hasA = keys.has(a);
    const hasB = keys.has(b);
    if (hasA && hasB) together = true;
    if (hasA) sawA = true;
    if (hasB) sawB = true;
  }
  return sawA && sawB && !together;
}

/** Fork, terminal and overlay facts the board can show without a second model. */
export function boardOutcomes(model: Model): BoardOutcomes {
  const siblings = exclusiveSiblingPairs(model);
  const forks = new Map<string, ForkMark>();
  const forkCommands = new Set<string>();
  const terminals = new Set<string>();

  for (const lane of latestBySlug(model.swimlanes)) {
    const rows = Array.isArray(lane.raw.transitions) ? (lane.raw.transitions as Record<string, unknown>[]) : [];
    for (const t of rows) {
      const after = (t.after as { id?: unknown } | undefined)?.id;
      if (!after) continue;
      const next = Array.isArray(t.next) ? t.next : [];
      if (next.length === 0) terminals.add(slugKey('event', asId(after)));
    }
  }

  for (const slice of latestSliceBySlug(model).values()) {
    if (slice.kind !== 'commandSlice' || slice.events.length < 2) continue;
    const unique = [...new Set(slice.events.map((e) => slugKey('event', e.id)))];
    if (unique.length < 2) continue;
    const alt = new Set<string>();
    for (let i = 0; i < unique.length; i++) {
      for (let j = i + 1; j < unique.length; j++) {
        const a = unique[i];
        const b = unique[j];
        if (!a || !b) continue;
        if (siblings.has(pairKey(a, b)) || exclusiveByScenario(slice, a, b)) {
          alt.add(a);
          alt.add(b);
        }
      }
    }
    if (alt.size < 2) continue;
    const ordered = unique.filter((k) => alt.has(k));
    const groups = clusterCoEmitted(slice, ordered);
    if (groups.length < 2) continue;
    if (slice.command) forkCommands.add(slugKey('command', slice.command.id));
    groups.forEach((group, i) => {
      const mark = { index: i + 1, of: groups.length };
      for (const key of group) forks.set(key, mark);
    });
  }

  return { forks, forkCommands, terminals };
}

/** Version-free keys the scenario overlay lights: given, command, outcome. */
export function scenarioOverlayKeys(slice: SliceView, scenario: ScenarioView): Set<string> {
  const keys = new Set<string>();
  for (const e of scenario.given) keys.add(slugKey(e.kind, e.id));
  for (const e of scenario.when) keys.add(slugKey(e.kind, e.id));
  if (slice.kind === 'commandSlice' && slice.command) keys.add(slugKey('command', slice.command.id));
  if (slice.kind === 'automationSlice' && slice.processor) keys.add(slugKey('processor', slice.processor.id));
  for (const e of scenario.thenEmits) keys.add(slugKey('event', e.id));
  if (scenario.thenState) keys.add(slugKey(scenario.thenState.kind, scenario.thenState.id));
  if (scenario.thenCommand) keys.add(slugKey('command', scenario.thenCommand.id));
  return keys;
}

export function marksForEntity(
  entity: Entity,
  outcomes: BoardOutcomes,
): { fork?: ForkMark | true; terminal?: boolean } {
  const key = slugKey(entity.kind, entity.id);
  if (entity.kind === 'event') {
    return {
      fork: outcomes.forks.get(key),
      terminal: outcomes.terminals.has(key) || undefined,
    };
  }
  if (entity.kind === 'command' && outcomes.forkCommands.has(key)) return { fork: true };
  return {};
}
