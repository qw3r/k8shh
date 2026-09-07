import React from 'react';
import { Box, Text } from 'ink';
import type { AppState, Mode } from '../state/store.js';
import { theme } from '../theme.js';

interface StatusBarProps {
  state: AppState;
  dirty: boolean;
  help: string;
}

const statusBadge = (kind: 'info' | 'error' | 'success'): { label: string; bg: string } | null => {
  if (kind === 'success') return { label: ' OKAY! ', bg: theme.success };
  if (kind === 'error') return { label: ' ERROR ', bg: theme.error };
  return null;
};

/** vim-style mode word shown in the accent block on the left. */
const modeLabel = (kind: Mode['kind']): string =>
  ({
    browse: 'NORMAL',
    filter: 'FILTER',
    select: 'SELECT',
    editName: 'EDIT',
    editValue: 'EDIT',
    valueModal: 'VALUE',
    confirmSave: 'CONFIRM',
    confirmDiscard: 'CONFIRM',
    authError: 'AUTH',
    restartProgress: 'RESTART',
    themeSelect: 'THEME',
  })[kind] ?? 'NORMAL';

/** Keys that mutate: save persists to the cluster; delete/reset discard data. */
const keyColor = (key: string): string =>
  key === 's' ? theme.success : key === 'd' || key === 'x' ? theme.error : theme.accent;

/** btop-style keybind bar: `[key] label` entries, key highlighted, space-grouped. */
function HelpLine({ help }: { help: string }) {
  return (
    <Text wrap="truncate-end">
      {help.split(' · ').map((part, i) => {
        const sp = part.indexOf(' ');
        const key = sp === -1 ? part : part.slice(0, sp);
        const label = sp === -1 ? '' : part.slice(sp);
        return (
          <React.Fragment key={i}>
            {i > 0 ? <Text>{'  '}</Text> : null}
            <Text dimColor>[</Text>
            <Text bold color={keyColor(key)}>
              {key}
            </Text>
            <Text dimColor>]</Text>
            <Text dimColor>{label}</Text>
          </React.Fragment>
        );
      })}
    </Text>
  );
}

/** Bottom bar: mode block + secret + dirty indicator, then a status or help line. */
export function StatusBar({ state, dirty, help }: StatusBarProps) {
  return (
    <Box flexDirection="column" width="100%" paddingX={1}>
      <Box justifyContent="space-between">
        <Box>
          <Text bold color={theme.on} backgroundColor={theme.accent}>
            {` ${modeLabel(state.mode.kind)} `}
          </Text>
          <Text> {state.currentSecret ?? '—'}</Text>
        </Box>
        {dirty ? <Text color={theme.warn}>● unsaved</Text> : <Text color={theme.muted}>○ clean</Text>}
      </Box>
      {state.status ? (
        <Box>
          {statusBadge(state.status.kind) ? (
            <Text bold color="black" backgroundColor={statusBadge(state.status.kind)!.bg}>
              {statusBadge(state.status.kind)!.label}
            </Text>
          ) : null}
          <Text
            color={
              state.status.kind === 'error'
                ? theme.error
                : state.status.kind === 'success'
                  ? theme.success
                  : theme.muted
            }
            wrap="truncate-end"
          >
            {statusBadge(state.status.kind) ? ` ${state.status.text}` : state.status.text}
          </Text>
        </Box>
      ) : (
        <HelpLine help={help} />
      )}
    </Box>
  );
}
