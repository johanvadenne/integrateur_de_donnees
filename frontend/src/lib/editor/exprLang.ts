/** Langage CM6 minimal pour expressions BorderFlow (+ approx. Rust DSL). */

import { StreamLanguage } from '@codemirror/language';

const KEYWORDS = new Set([
	'and',
	'or',
	'not',
	'true',
	'false',
	'null',
	'if',
	'else',
	'let',
	'return',
	'upper',
	'lower',
	'len',
	'row',
	'rows',
	'input',
	'output'
]);

export const expressionLanguage = StreamLanguage.define({
	name: 'bf-expression',
	token(stream) {
		if (stream.eatSpace()) return null;
		if (stream.match(/\/\/.*/)) return 'comment';
		if (stream.match(/\/\*([^*]|\*(?!\/))*\*\//)) return 'comment';
		if (stream.match(/"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'/)) return 'string';
		if (stream.match(/\d+(\.\d+)?/)) return 'number';
		if (stream.match(/&&|\|\||==|!=|<=|>=|\.\.\.|[+\-*/%<>=!()[\]{}.,;:]/)) {
			return 'operator';
		}
		if (stream.match(/[A-Za-z_][\w]*/)) {
			const w = stream.current();
			if (KEYWORDS.has(w)) return 'keyword';
			return 'variableName';
		}
		stream.next();
		return null;
	}
});
