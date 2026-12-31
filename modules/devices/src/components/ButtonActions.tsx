import { useState } from 'react';
import { Button, Dialog, Segmented, cx, useRetained } from '@dendro/components/ui';
import type { Bank, Mapping } from '../lib/devices';
import {
  ACTIONS,
  MODIFIERS,
  actionOf,
  isShortcut,
  keyList,
  mappingOf,
  type Action,
  type ActionGroup,
  type Modifier,
} from '../lib/keys';
import type { Texts } from '../lib/texts';
import { Row, Select } from './parts';

interface ButtonActionsProps {
  t: Texts;
  keys: Bank['keys'];
  /** The codes of the letters A to Z on this keyboard. */
  letters: number[];
  onChange: (keys: Bank['keys']) => void;
}

/** What each button of the mouse does, alone and while G-Shift is held. */
export const ButtonActions = ({ t, keys, letters, onChange }: ButtonActionsProps) => {
  const [layer, setLayer] = useState(0);
  /** The button whose shortcut is being chosen. */
  const [asked, setAsked] = useState<{ button: number; mapping: Mapping } | null>(null);
  const shown = useRetained(asked);
  const list = keyList(letters, t.keyNames);

  const set = (button: number, mapping: Mapping) =>
    onChange(
      keys.map((side, index) =>
        index === layer ? side.map((old, place) => (place === button ? mapping : old)) : side,
      ) as Bank['keys'],
    );
  const shortcutName = ([, , held, code]: Mapping) =>
    [
      ...(Object.keys(MODIFIERS) as Modifier[]).filter((name) => held & MODIFIERS[name]).map((name) => t.modifiers[name]),
      list.find((key) => key.code === code)?.label ?? '?',
    ].join(' + ');

  return (
    <>
      <div className="dv-pair">
        <Segmented
          label={t.layer}
          value={String(layer)}
          options={[
            { value: '0', label: t.layers.normal },
            { value: '1', label: t.layers.shift },
          ]}
          onChange={(next) => setLayer(Number(next))}
        />
        <p>{layer ? t.layerHint : t.leftKept}</p>
      </div>
      {keys[layer].map((mapping, button) => {
        const name = t.buttonNames[button];
        const action = actionOf(mapping);
        return (
          <Row key={button} title={name}>
            <Select
              label={name}
              value={action ?? 'current'}
              disabled={layer === 0 && button === 0}
              onChange={(value) => {
                if (value === 'shortcut') {
                  setAsked({ button, mapping: isShortcut(mapping) ? mapping : [128, 2, 0, list[0].code] });
                } else set(button, mappingOf(value as Action));
              }}
            >
              {!action && (
                <option value="current">{isShortcut(mapping) ? shortcutName(mapping) : t.unknownAction}</option>
              )}
              {(Object.keys(ACTIONS) as ActionGroup[]).map((group) => (
                <optgroup key={group} label={t.groups[group]}>
                  {Object.keys(ACTIONS[group]).map((id) => (
                    <option key={id} value={id}>
                      {t.actions[id as Action]}
                    </option>
                  ))}
                </optgroup>
              ))}
              <optgroup label={t.groups.others}>
                <option value="shortcut">{t.shortcut}</option>
                <option value="none">{t.actions.none}</option>
              </optgroup>
            </Select>
          </Row>
        );
      })}
      <Dialog
        open={asked !== null}
        onClose={() => setAsked(null)}
        label={shown && t.shortcutTitle(t.buttonNames[shown.button])}
        className="dv-dialog"
      >
        {shown && (
          <>
            <div className="dc-field">
              <span className="dc-field__label">{t.modifiersLabel}</span>
              <div className="dc-chips" role="group" aria-label={t.modifiersLabel}>
                {(Object.keys(MODIFIERS) as Modifier[]).map((name) => {
                  const [kind, use, held, code] = shown.mapping;
                  const on = (held & MODIFIERS[name]) !== 0;
                  return (
                    <button
                      key={name}
                      type="button"
                      className={cx('dc-chip', on && 'is-on')}
                      aria-pressed={on}
                      onClick={() => setAsked({ ...shown, mapping: [kind, use, held ^ MODIFIERS[name], code] })}
                    >
                      {t.modifiers[name]}
                    </button>
                  );
                })}
              </div>
            </div>
            <div className="dc-field">
              <span className="dc-field__label">{t.shortcutKey}</span>
              <Select
                label={t.shortcutKey}
                value={String(shown.mapping[3])}
                onChange={(code) => setAsked({ ...shown, mapping: [128, 2, shown.mapping[2], Number(code)] })}
              >
                {list.map(({ code, label }) => (
                  <option key={code} value={code}>
                    {label}
                  </option>
                ))}
              </Select>
            </div>
            <div className="dv-dialog__foot">
              <strong>{shortcutName(shown.mapping)}</strong>
              <Button size="sm" onClick={() => setAsked(null)}>
                {t.cancel}
              </Button>
              <Button
                size="sm"
                variant="primary"
                onClick={() => {
                  set(shown.button, shown.mapping);
                  setAsked(null);
                }}
              >
                {t.choose}
              </Button>
            </div>
          </>
        )}
      </Dialog>
    </>
  );
};
