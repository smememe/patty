/** デモで動くアクション。開く・マウス・キーなどは、設定できるだけで動かない。 */
export const demoRuns = action => (action.type === 'sequence' ? action.steps.some(demoRuns) : ['memo', 'wip', 'sound'].includes(action.type));
