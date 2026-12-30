import { registerKnowledge } from '../shared/host.ts';
import type { CommandHost } from '../shared/host.ts';

export default function knowledge(omp: CommandHost) {
  registerKnowledge(omp, 'omp');
}
