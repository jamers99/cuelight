import { describe, expect, it } from 'vitest';
import { firewallSteps, portOf } from './firewall';

describe('firewallSteps', () => {
  it('gives Linux users the command for their firewall', () => {
    const s = firewallSteps({ os: 'linux', tool: 'ufw', command: 'sudo ufw allow 7700/tcp', opened: false }, '7700');
    expect(s.command?.text).toBe('sudo ufw allow 7700/tcp');
    expect(s.steps[0]).toContain('ufw');
  });

  it('says so when the installer already opened the port', () => {
    const s = firewallSteps({ os: 'linux', tool: 'ufw', command: 'sudo ufw allow Cuelight', opened: true }, '7700');
    expect(s.lead).toContain('network');
    expect(s.steps[0]).toContain('installer');
    expect(s.command?.label).toContain('closed');
  });

  it('blames the firewall first when the port may be shut', () => {
    const s = firewallSteps({ os: 'linux', tool: 'ufw', command: 'sudo ufw allow Cuelight', opened: false }, '7700');
    expect(s.lead).toContain('firewall');
  });

  it('names the port when it has no command', () => {
    const s = firewallSteps({ os: 'linux', tool: null, command: null, opened: false }, '7701');
    expect(s.command).toBeNull();
    expect(s.steps[0]).toContain('7701');
  });

  it('warns Windows users about Public networks', () => {
    const s = firewallSteps({ os: 'windows', tool: null, command: 'netsh advfirewall ...', opened: false }, '7700');
    expect(s.steps.join(' ')).toContain('Public');
    expect(s.command?.label).toContain('administrator');
  });

  it('points Mac users at the firewall settings', () => {
    const s = firewallSteps({ os: 'macos', tool: null, command: null, opened: false }, '7700');
    expect(s.steps.join(' ')).toContain('Firewall');
    expect(s.command).toBeNull();
  });

  it('always mentions guest Wi-Fi', () => {
    for (const os of ['linux', 'windows', 'macos']) {
      expect(firewallSteps({ os, tool: null, command: null, opened: false }, '7700').also).toContain('guest');
    }
  });
});

describe('portOf', () => {
  it('reads the port from the join address', () => {
    expect(portOf('http://192.168.1.150:7700/')).toBe('7700');
    expect(portOf(undefined)).toBe('7700');
    expect(portOf('nonsense')).toBe('7700');
  });
});
