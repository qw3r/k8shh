import React from 'react';
import { Box, Text } from 'ink';
import { theme } from '../theme.js';

/**
 * btop-style titled panel: rounded box whose title sits inside the top border,
 * e.g. `╭─ prod/db-creds ─────╮`. Ink can't draw a label into a border, so the
 * top edge is a hand-built Text line stacked over a `borderTop={false}` box —
 * the box's `│`/`╰╯` join the manual top corners.
 */

export interface TopBorderParts {
  lead: string; // `╭─ ` (border color)
  title: string; // the title (title color)
  extra: string; // ` · extra` or '' (dim)
  tail: string; // ` ───╮` (border color)
}

/**
 * Pure top-border math. The four returned segments concatenate to exactly
 * `width` chars. Title (then extra) is truncated so at least one fill dash and
 * both corners always fit.
 */
export function topBorderParts(title: string, width: number, extra?: string): TopBorderParts {
  const LEAD = '╭─ '; // corner + dash + space (3)
  const TRAIL = 2; // space before dashes + end corner ╮
  let t = title;
  let ex = extra ? ` · ${extra}` : '';
  let fill = width - LEAD.length - TRAIL - t.length - ex.length;
  if (fill < 1 && ex) {
    ex = '';
    fill = width - LEAD.length - TRAIL - t.length;
  }
  if (fill < 1) {
    const avail = width - LEAD.length - TRAIL - 1; // leave 1 dash
    t = avail <= 1 ? '' : `${t.slice(0, avail - 1)}…`;
    fill = width - LEAD.length - TRAIL - t.length - ex.length;
  }
  fill = Math.max(1, fill);
  return { lead: LEAD, title: t, extra: ex, tail: ` ${'─'.repeat(fill)}╮` };
}

interface TitledBoxProps {
  title: string;
  width: number;
  extra?: string;
  height?: number;
  color?: string; // frame color
  titleColor?: string; // title text color
  children: React.ReactNode;
}

export function TitledBox({
  title,
  width,
  extra,
  height,
  color = theme.border,
  titleColor = theme.accent,
  children,
}: TitledBoxProps) {
  const parts = topBorderParts(title, width, extra);
  return (
    <Box flexDirection="column" width={width} height={height}>
      <Text wrap="truncate-end">
        <Text color={color}>{parts.lead}</Text>
        <Text bold color={titleColor}>
          {parts.title}
        </Text>
        {parts.extra ? <Text dimColor>{parts.extra}</Text> : null}
        <Text color={color}>{parts.tail}</Text>
      </Text>
      <Box
        flexDirection="column"
        flexGrow={1}
        borderStyle="round"
        borderTop={false}
        borderColor={color}
        paddingX={1}
      >
        {children}
      </Box>
    </Box>
  );
}
