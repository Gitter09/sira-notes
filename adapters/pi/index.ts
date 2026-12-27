import { registerKnowledge, type CommandHost } from '../shared/host.ts';

export default function knowledge(pi: CommandHost) {
  registerKnowledge(pi, 'pi');
}
