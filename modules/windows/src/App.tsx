import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { PageProps } from '@dendro/components/ModulePage';
import { useToasts } from '@dendro/components/ModulePage';
import { IconChevronDown, IconCube, IconSearch } from '@dendro/components/icons';
import { Button, Field, Keys, Segmented, TextButton, Toasts, Toggle, cx } from '@dendro/components/ui';
import { ScreenPreview } from './ScreenPreview';
import { texts, type Texts } from './lib/texts';
import {
  DEFAULT,
  LIMITS,
  SHORTCUT,
  appName,
  isCs2,
  isValid,
  newRule,
  sameRule,
  usualSizes,
  watchWindows,
  windowIcon,
  windows,
  type OpenWindow,
  type Problem,
  type Rule,
  type WindowsState,
} from './lib/windows';

/** What the right side shows: an open window, or a rule whose window is not there. */
type Choice = { window: number; pid: number } | { rule: string };

const delay = (index: number) => ({ '--i': index }) as React.CSSProperties;

export const App = ({ language, present }: PageProps) => {
  const t = texts[language];
  const [state, setState] = useState<WindowsState | null>(null);
  const [choice, setChoice] = useState<Choice | null>(null);
  /** The rule being changed, until it is saved. */
  const [draft, setDraft] = useState<Rule | null>(null);
  const [working, setWorking] = useState<'place' | 'save' | 'restore' | null>(null);
  const { toasts, notify, dismiss } = useToasts();

  const say = useCallback(
    (problem: unknown) => notify('warn', t.problems[problem as Problem] ?? t.problems.refused),
    [notify, t],
  );
  const latest = useRef({ say, notify, t });
  latest.current = { say, notify, t };

  useEffect(
    () =>
      watchWindows(setState, (notice) => {
        const { say: warn, notify: tell, t: words } = latest.current;
        if (notice.type === 'problem') warn(notice.problem);
        else tell('ok', words.allRestored);
      }),
    [],
  );
  useEffect(() => {
    if (present) void windows.state().then(setState, (problem) => latest.current.say(problem));
  }, [present]);

  /** The chosen window or rule, or the first one when what was chosen is gone. */
  const chosen = useMemo((): { window: OpenWindow | null; rule: Rule | null } | null => {
    if (!state) return null;
    const ruleOf = (id: string | null) => state.rules.find((rule) => rule.id === id) ?? null;
    if (choice && 'window' in choice) {
      const window = state.windows.find(({ handle, pid }) => handle === choice.window && pid === choice.pid);
      if (window) return { window, rule: ruleOf(window.rule) };
    } else if (choice) {
      const rule = ruleOf(choice.rule) ?? (draft?.id === choice.rule ? draft : null);
      if (rule) return { window: null, rule };
    }
    const [first] = state.windows;
    return first ? { window: first, rule: ruleOf(first.rule) } : { window: null, rule: ruleOf(DEFAULT) };
  }, [state, choice, draft]);

  // A window without a rule starts from the default one. Kept while the same window is chosen, so
  // its identifier does not change under the page.
  const windowOf = chosen?.window ?? null;
  const fresh = useMemo(
    () => (state && windowOf && !chosen?.rule ? newRule(state, windowOf, language) : null),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [state?.rules, windowOf?.handle, windowOf?.pid, chosen?.rule, language],
  );
  const base = chosen?.rule ?? fresh;
  const rule = draft ?? base;

  const select = (next: Choice) => {
    setDraft(null);
    setChoice(next);
  };
  const add = async () => {
    const exe = await windows.browse().catch(() => null);
    if (!exe || !state) return;
    const known = state.rules.find((other) => other.exe.toLowerCase() === exe.toLowerCase());
    if (known) return select({ rule: known.id });
    const rule = newRule(state, { exe, title: '' }, language);
    setChoice({ rule: rule.id });
    setDraft(rule);
  };

  const run = async (kind: 'place' | 'save' | 'restore', action: () => Promise<WindowsState>, done?: string) => {
    setWorking(kind);
    try {
      setState(await action());
      if (done) notify('ok', done);
      return true;
    } catch (problem) {
      say(problem);
      // Saving comes before placing, so the rule may be there all the same.
      void windows.state().then(setState, () => undefined);
      return false;
    } finally {
      setWorking(null);
    }
  };

  // What was said meanwhile waits for the page to come back.
  if (!present) return null;
  return (
    <div className="dc-view dm-page dm-split">
      <Side
        t={t}
        language={language}
        state={state}
        chosen={chosen}
        draft={draft}
        onSelect={select}
        onAdd={add}
        onRestoreAll={() => run('restore', windows.restoreAll, t.allRestored)}
      />
      {state && chosen && rule && base && (
        <Editor
          key={windowOf ? `${windowOf.handle}:${windowOf.pid}` : rule.id}
          t={t}
          language={language}
          state={state}
          window={windowOf}
          rule={rule}
          saved={state.rules.some(({ id }) => id === rule.id)}
          changed={draft !== null && !sameRule(draft, base)}
          working={working}
          onChange={(patch) => setDraft({ ...rule, ...patch })}
          onPlace={async () => {
            if (windowOf && (await run('place', () => windows.place(windowOf, rule)))) setDraft(null);
          }}
          onSave={async () => {
            if (await run('save', () => windows.save(rule), t.savedNow)) setDraft(null);
          }}
          onRestore={() => windowOf && run('restore', () => windows.restore(windowOf), t.restored)}
          onForget={async () => {
            if (await run('save', () => windows.forget(rule))) setDraft(null);
          }}
        />
      )}
      <Toasts items={toasts} onDismiss={dismiss} />
    </div>
  );
};

// --- Left column ---

const AppIcon = ({ window, name, large }: { window: OpenWindow | null; name: string; large?: boolean }) => {
  const [image, setImage] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    setImage(null);
    if (window) void windowIcon(window).then((found) => live && setImage(found));
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [window?.handle, window?.pid]);
  return (
    <span className={cx('dw-icon', large && 'dw-icon--large', image && 'has-image')} aria-hidden="true">
      {image ? <img src={image} alt="" /> : name ? name[0].toUpperCase() : <IconCube size={large ? 20 : 15} />}
    </span>
  );
};

interface SideProps {
  t: Texts;
  language: 'fr' | 'en';
  state: WindowsState | null;
  chosen: { window: OpenWindow | null; rule: Rule | null } | null;
  draft: Rule | null;
  onSelect: (choice: Choice) => void;
  onAdd: () => void;
  onRestoreAll: () => void;
}

const Side = ({ t, language, state, chosen, draft, onSelect, onAdd, onRestoreAll }: SideProps) => {
  const [query, setQuery] = useState('');
  const field = useRef<HTMLInputElement | null>(null);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey || event.shiftKey || event.key.toLowerCase() !== 'f') return;
      event.preventDefault();
      field.current?.select();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const found = (...parts: string[]) => parts.join(' ').toLowerCase().includes(query.trim().toLowerCase());
  const open = (state?.windows ?? [])
    .map((window) => ({ window, name: appName(window.exe, window.title, language) }))
    .filter(({ window, name }) => found(name, window.exe, window.title));
  const used = new Set(state?.windows.map((window) => window.rule));
  const saved = (state?.rules ?? []).filter(
    (rule) => rule.id !== DEFAULT && !used.has(rule.id) && found(rule.name, rule.exe, rule.title),
  );
  // An app that has just been added is shown before it is saved.
  if (draft && !chosen?.window && draft.id !== DEFAULT && !state?.rules.some(({ id }) => id === draft.id)) {
    saved.push(draft);
  }
  const others = found(t.others);

  return (
    <aside className="dm-side">
      <h1>{t.title}</h1>
      <label className="dw-search">
        <IconSearch size={15} />
        <input
          ref={field}
          type="text"
          placeholder={t.search}
          aria-label={t.search}
          spellCheck={false}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onKeyDown={(event) => event.key === 'Escape' && setQuery('')}
        />
      </label>
      <nav className="dw-list">
        {open.length > 0 && <h2 className="dm-group">{t.open}</h2>}
        {open.map(({ window, name }, index) => (
          <button
            key={`${window.handle}:${window.pid}`}
            type="button"
            className="dm-item"
            style={delay(index)}
            aria-current={
              (chosen?.window?.handle === window.handle && chosen.window.pid === window.pid) || undefined
            }
            onClick={() => onSelect({ window: window.handle, pid: window.pid })}
          >
            <AppIcon window={window} name={name} />
            <span className="dm-item__text">
              <strong>{name}</strong>
              <small>{window.title}</small>
            </span>
            {(window.placed || window.minimized) && (
              <span className={cx('dw-mark', window.placed && 'is-placed')}>
                {window.placed ? t.placed : t.minimized}
              </span>
            )}
          </button>
        ))}
        {saved.length > 0 && <h2 className="dm-group">{t.saved}</h2>}
        {saved.map((rule, index) => (
          <button
            key={rule.id}
            type="button"
            className="dm-item"
            style={delay(open.length + index)}
            aria-current={(!chosen?.window && chosen?.rule?.id === rule.id) || undefined}
            onClick={() => onSelect({ rule: rule.id })}
          >
            <AppIcon window={null} name={rule.name} />
            <span className="dm-item__text">
              <strong>{rule.name}</strong>
              <small>
                {t.size(rule.width, rule.height)}
                {rule.auto && ` · ${t.automatic}`}
              </small>
            </span>
          </button>
        ))}
        {others && state && (
          <button
            type="button"
            className="dm-item dw-others"
            style={delay(open.length + saved.length)}
            aria-current={(!chosen?.window && chosen?.rule?.id === DEFAULT) || undefined}
            onClick={() => onSelect({ rule: DEFAULT })}
          >
            <AppIcon window={null} name="" />
            <span className="dm-item__text">
              <strong>{t.others}</strong>
              <small>{t.othersHint}</small>
            </span>
          </button>
        )}
        {state && !others && open.length + saved.length === 0 && <p className="dw-nothing">{t.nothing}</p>}
      </nav>
      <div className="dw-foot">
        <TextButton onClick={onAdd}>{t.add}</TextButton>
        {state?.windows.some((window) => window.placed) && (
          <TextButton onClick={onRestoreAll}>{t.restoreAll}</TextButton>
        )}
      </div>
      {state && (
        <p className="dw-shortcut">
          {state.shortcut ? (
            <>
              <Keys shortcut={SHORTCUT} /> {t.shortcut}
            </>
          ) : (
            t.shortcutTaken
          )}
        </p>
      )}
    </aside>
  );
};

// --- Right side ---

interface NumberFieldProps {
  label: string;
  value: number;
  limits: readonly [number, number];
  onChange: (value: number) => void;
}

/** A size in pixels. What is typed counts once it is within the limits. */
const NumberField = ({ label, value, limits, onChange }: NumberFieldProps) => {
  const [typed, setTyped] = useState<string | null>(null);
  const [min, max] = limits;
  return (
    <Field
      className="dw-number"
      label={label}
      inputMode="numeric"
      value={typed ?? String(value)}
      onChange={(event) => {
        const text = event.target.value.replace(/\D/g, '').slice(0, 5);
        setTyped(text);
        if (Number(text) >= min && Number(text) <= max) onChange(Number(text));
      }}
      onBlur={() => setTyped(null)}
      onKeyDown={(event) => {
        const by = { ArrowUp: 10, ArrowDown: -10 }[event.key];
        if (!by) return;
        event.preventDefault();
        setTyped(null);
        onChange(Math.min(max, Math.max(min, value + by)));
      }}
    />
  );
};

interface EditorProps {
  t: Texts;
  language: 'fr' | 'en';
  state: WindowsState;
  window: OpenWindow | null;
  rule: Rule;
  saved: boolean;
  changed: boolean;
  working: 'place' | 'save' | 'restore' | null;
  onChange: (patch: Partial<Rule>) => void;
  onPlace: () => void;
  onSave: () => void;
  onRestore: () => void;
  onForget: () => void;
}

const Editor = (props: EditorProps) => {
  const { t, language, state, window: target, rule, saved, changed, working, onChange } = props;
  const [more, setMore] = useState(false);
  const isDefault = rule.id === DEFAULT;
  const scroller = useRef<HTMLDivElement | null>(null);
  const rows = useRef<HTMLDivElement | null>(null);
  // The settings that open are below: the page follows them as they unfold.
  useEffect(() => {
    if (!more || !rows.current) return undefined;
    const observer = new ResizeObserver(() => scroller.current?.scrollTo({ top: scroller.current.scrollHeight }));
    observer.observe(rows.current);
    const timer = window.setTimeout(() => observer.disconnect(), 700);
    return () => {
      window.clearTimeout(timer);
      observer.disconnect();
    };
  }, [more]);
  // Without its window, a rule is drawn on the screen the others are on.
  const { screenWidth: width, screenHeight: height } = target ??
    state.windows[0] ?? { screenWidth: window.screen.width, screenHeight: window.screen.height };
  const name = target ? appName(target.exe, target.title, language) : isDefault ? '' : rule.name;
  const detail = target ? target.title : isDefault ? t.othersHint : rule.exe || rule.title;
  const valid = isValid(rule);
  const sizes = usualSizes(width, height);

  return (
    <section className="dm-main">
      <div className="dm-scroll dw-editor" ref={scroller}>
        <header className="dw-head">
          <AppIcon window={target} name={name} large />
          <div>
            <h2>{name || t.others}</h2>
            <p title={detail}>{detail}</p>
          </div>
        </header>
        <ScreenPreview rule={rule} width={width} height={height} onChange={onChange} />
        <div className="dw-sizes">
          <div className="dc-chips" role="group" aria-label={t.screen(width, height)}>
            {sizes.map((size) => {
              const on = Math.min(rule.width, width) === size.width && Math.min(rule.height, height) === height;
              return (
                <button
                  key={size.id}
                  type="button"
                  className={cx('dc-chip', on && 'is-on')}
                  aria-pressed={on}
                  onClick={() => onChange({ width: size.width, height })}
                >
                  {t.sizes[size.id]}
                </button>
              );
            })}
          </div>
          <span className="dw-screen-size">{t.screen(width, height)}</span>
        </div>
        <div className="dw-place">
          <NumberField
            label={t.width}
            value={rule.width}
            limits={LIMITS.width}
            onChange={(value) => onChange({ width: value })}
          />
          <span className="dw-by" aria-hidden="true">
            ×
          </span>
          <NumberField
            label={t.height}
            value={rule.height}
            limits={LIMITS.height}
            onChange={(value) => onChange({ height: value })}
          />
          <div className="dc-field dw-align">
            <span className="dc-field__label">{t.align}</span>
            <Segmented
              label={t.align}
              value={rule.align}
              options={[
                { value: 'left', label: t.left },
                { value: 'center', label: t.center },
                { value: 'right', label: t.right },
              ]}
              onChange={(align) => onChange({ align })}
            />
          </div>
        </div>
        {isCs2(rule.exe) && <p className="dw-tip">{t.cs2}</p>}
        <div className="dw-rows" ref={rows}>
          {!isDefault && (
            <>
              <Row title={t.auto} hint={t.autoHint}>
                <Toggle label={t.auto} checked={rule.auto} onChange={(auto) => onChange({ auto })} />
              </Row>
              <div className={cx('dm-fold', rule.auto && 'is-open')}>
                <div>
                  <Row title={t.fullOnly} hint={t.fullOnlyHint}>
                    <Toggle label={t.fullOnly} checked={rule.fullOnly} onChange={(fullOnly) => onChange({ fullOnly })} />
                  </Row>
                </div>
              </div>
            </>
          )}
          <Row title={t.borderless} hint={t.borderlessHint}>
            <Toggle
              label={t.borderless}
              checked={rule.borderless}
              onChange={(borderless) => onChange({ borderless })}
            />
          </Row>
          {!isDefault && (
            <>
              <button
                type="button"
                className={cx('dm-row dw-more', more && 'is-open')}
                aria-expanded={more}
                onClick={() => setMore(!more)}
              >
                <strong>{t.more}</strong>
                <IconChevronDown size={16} />
              </button>
              <div className={cx('dm-fold', more && 'is-open')}>
                <div>
                  <div className="dw-fields">
                    <Field
                      label={t.name}
                      value={rule.name}
                      maxLength={200}
                      onChange={(event) => onChange({ name: event.target.value })}
                    />
                    <div className="dw-exe">
                      <Field
                        label={t.exe}
                        hint={t.exeHint}
                        value={rule.exe}
                        maxLength={200}
                        onChange={(event) => onChange({ exe: event.target.value })}
                      />
                      <TextButton
                        onClick={() =>
                          void windows.browse().then(
                            (exe) => exe && onChange({ exe }),
                            () => undefined,
                          )
                        }
                      >
                        {t.browse}
                      </TextButton>
                    </div>
                    <Field
                      label={t.contains}
                      hint={t.containsHint}
                      value={rule.title}
                      maxLength={200}
                      onChange={(event) => onChange({ title: event.target.value })}
                    />
                  </div>
                </div>
              </div>
            </>
          )}
        </div>
      </div>
      <footer className="dm-foot">
        {target && (
          <Button
            variant="primary"
            disabled={!valid || target.minimized || working !== null}
            busy={working === 'place'}
            onClick={props.onPlace}
          >
            {t.place}
          </Button>
        )}
        {(changed || !saved) && (!target || changed) && (
          <Button
            variant={target ? 'quiet' : 'primary'}
            disabled={!valid || working !== null}
            busy={working === 'save'}
            onClick={props.onSave}
          >
            {t.save}
          </Button>
        )}
        {target?.placed && (
          <Button disabled={working !== null} busy={working === 'restore'} onClick={props.onRestore}>
            {t.restore}
          </Button>
        )}
        <span className="dm-foot__space">
          {!valid ? t.invalid : target?.minimized ? t.problems.minimized : null}
        </span>
        {saved && !isDefault && (
          <TextButton disabled={working !== null} onClick={props.onForget}>
            {t.forget}
          </TextButton>
        )}
      </footer>
    </section>
  );
};

const Row = ({ title, hint, children }: { title: string; hint: string; children: React.ReactNode }) => (
  <div className="dm-row">
    <div className="dm-row__text">
      <strong>{title}</strong>
      <small>{hint}</small>
    </div>
    {children}
  </div>
);
