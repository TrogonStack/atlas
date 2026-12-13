import { enumerationRefId, type Entity, type FieldSpec, type Model } from '@/lib/model';

function valuesOf(entity: Entity): string[] {
  return Array.isArray(entity.raw.values) ? entity.raw.values.map(String) : [];
}

function namedEnum(field: FieldSpec) {
  const cfg = field.type?.enumeration;
  return cfg ? enumerationRefId(cfg.ref) : undefined;
}

type NamedEnumRef = {
  path: string;
  id: NonNullable<ReturnType<typeof namedEnum>>;
};

function collectNamedEnumRefs(fields: FieldSpec[], prefix = ''): NamedEnumRef[] {
  const refs: NamedEnumRef[] = [];
  for (const field of fields) {
    const name = String(field.name ?? '?');
    const path = prefix === '' ? name : `${prefix}.${name}`;
    const id = namedEnum(field);
    if (id) refs.push({ path, id });
    const nested = field.type?.object?.fields;
    if (Array.isArray(nested)) refs.push(...collectNamedEnumRefs(nested, path));
  }
  return refs;
}

export function EnumerationDetails({
  entity,
  model,
  onSelect,
}: {
  entity: Entity;
  model: Model;
  onSelect?: (key: string) => void;
}) {
  const values = valuesOf(entity);
  const refs = collectNamedEnumRefs(entity.fields);

  if (entity.kind !== 'enumeration' && refs.length === 0) return null;

  return (
    <section className="space-y-2">
      {entity.kind === 'enumeration' ? (
        <>
          <h3 className="font-semibold">Enumeration values</h3>
          {values.length === 0 ? (
            <p className="text-xs text-muted-foreground">This Enumeration declares no values.</p>
          ) : (
            <ul className="space-y-1">
              {values.map((value) => (
                <li key={value} className="font-mono text-xs">
                  {value}
                </li>
              ))}
            </ul>
          )}
        </>
      ) : null}
      {refs.length > 0 ? (
        <>
          <h3 className="font-semibold">Named enumeration refs</h3>
          <ul className="space-y-1">
            {refs.map(({ path, id }) => {
              const target = model.entities.find(
                (candidate) =>
                  candidate.kind === 'enumeration' &&
                  candidate.id.namespace === id.namespace &&
                  candidate.id.slug === id.slug &&
                  candidate.id.version === id.version,
              );
              const label = `${path}: ${id.namespace}/${id.slug}@${id.version}`;
              return (
                <li key={`${path}-${id.namespace}/${id.slug}@${id.version}`}>
                  {target && onSelect ? (
                    <button type="button" className="text-left text-xs underline" onClick={() => onSelect(target.key)}>
                      {label}
                    </button>
                  ) : (
                    <span className="font-mono text-xs">{label}</span>
                  )}
                </li>
              );
            })}
          </ul>
        </>
      ) : null}
    </section>
  );
}
