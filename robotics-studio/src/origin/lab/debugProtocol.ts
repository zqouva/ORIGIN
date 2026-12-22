// The upstream declaration is an ambient namespace, not an ES module.
// eslint-disable-next-line @typescript-eslint/triple-slash-reference
/// <reference path="../../../third_party/vscode-debug/debugProtocol.d.ts" />

/** The browser worker's supported DAP resume requests. This is not a complete DAP adapter. */
export type ResumeCommand = 'stepIn' | 'continue' | 'next' | 'stepOut';
export function browserResumeRequest(seq: number, command: ResumeCommand): DebugProtocol.Request {
  return { seq, type: 'request', command, arguments: { threadId: 1 } };
}
export function resumeSignal(request: DebugProtocol.Request): number {
  switch (request.command) {
    case 'stepIn': return 1;
    case 'continue': return 2;
    case 'next': return 3;
    case 'stepOut': return 4;
    default: throw new Error(`Unsupported browser debug request: ${request.command}`);
  }
}
