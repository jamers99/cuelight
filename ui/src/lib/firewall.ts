// What to tell someone whose phone can't reach the laptop. The laptop can't
// test its own firewall (its requests to its own network address skip it), so
// the Connect panel shows this when the remote is on and nothing has come in.

import type { FirewallHelp } from './types';

/** How long to wait for a phone before suggesting the firewall. */
export const FIREWALL_HINT_AFTER_MS = 20_000;

export interface FirewallSteps {
  /** Follows "Phone page staying blank?": the likeliest reason. */
  lead: string;
  steps: string[];
  /** A command to copy, with the words that introduce it. */
  command: { label: string; text: string } | null;
  /** Shown last: the other usual reason, the network itself. */
  also: string;
}

/** Steps for this computer's system, and a command to copy when there is one. */
export function firewallSteps(help: FirewallHelp, port: string): FirewallSteps {
  const steps: string[] = [];
  let command: FirewallSteps['command'] = null;
  if (help.os === 'windows') {
    steps.push('When Windows asked whether to allow Cuelight on networks, it needed Private networks ticked.');
    steps.push(
      'If this Wi-Fi is set to Public, Windows blocks phones anyway. In Settings, open Network & internet, then Wi-Fi, then this network, and pick Private.',
    );
    if (help.command) command = { label: 'Or run this once in PowerShell as administrator:', text: help.command };
  } else if (help.os === 'macos') {
    steps.push('If the Mac asked whether Cuelight may accept incoming connections, choose Allow.');
    steps.push('Otherwise open System Settings, then Network, then Firewall, then Options, and allow Cuelight.');
  } else if (help.opened) {
    const which = help.tool ? ` (${help.tool})` : '';
    steps.push(`Cuelight's installer already let phones through this computer's firewall${which}.`);
    if (help.command) command = { label: 'If someone has closed it since, run this once in a terminal:', text: help.command };
  } else if (help.command) {
    steps.push(`This computer's firewall (${help.tool}) doesn't ask; it quietly blocks phones.`);
    command = { label: 'Run this once in a terminal:', text: help.command };
  } else {
    steps.push(`Check that this computer's firewall lets in TCP port ${port}.`);
  }
  const also =
    'Still blank? Check the phone is on the same Wi-Fi, not mobile data or a guest network. Guest networks often keep devices apart.';
  const lead = help.opened
    ? "The firewall here is already open, so it's probably the network."
    : "This computer's firewall is probably blocking it.";
  return { lead, steps, command, also };
}

/** The port phones use, from the first join address. */
export function portOf(url: string | undefined): string {
  if (!url) return '7700';
  try {
    return new URL(url).port || '80';
  } catch {
    return '7700';
  }
}
