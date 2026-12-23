import { describe, expect, it } from 'vitest';
import { updateQuestion } from './cues';

const cue = (id: number, name: string) => ({ id, name, scene: id, fade: 3 });
const cues = [cue(1, 'Preshow'), cue(2, 'Sunrise'), cue(3, '')];

describe('updateQuestion', () => {
  it('names the cue it will replace', () => {
    expect(updateQuestion(cues, 1, 1)).toEqual({
      title: "Replace cue 2, Sunrise, with what's on stage?",
      body: undefined,
    });
  });
  it('says when another cue is live, or none is', () => {
    expect(updateQuestion(cues, 1, 0).body).toBe('Cue 1 is live now.');
    expect(updateQuestion(cues, 1, null).body).toBe('No cue is live now.');
  });
  it('leaves out a missing name', () => {
    expect(updateQuestion(cues, 2, 2).title).toBe("Replace cue 3 with what's on stage?");
  });
});
