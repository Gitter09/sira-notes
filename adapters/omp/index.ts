import { registerKnowledge, type CommandHost } from '../shared/host.ts';

export default function knowledge(omp: CommandHost) {
  registerKnowledge(omp, 'omp');
}
