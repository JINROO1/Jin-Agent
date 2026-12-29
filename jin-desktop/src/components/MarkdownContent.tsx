import React, { useState } from 'react';
import { Check, Copy } from 'lucide-react';

interface MarkdownContentProps {
  content: string;
  className?: string;
}

interface CodeBlockProps {
  language: string;
  code: string;
}

function CodeBlock({ language, code }: CodeBlockProps) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // fallback
    }
  };

  return (
    <div
      className="my-3 overflow-hidden rounded-lg border text-[13px]"
      style={{
        backgroundColor: 'var(--jin-surface)',
        borderColor: 'var(--jin-border)',
      }}
    >
      <div
        className="flex items-center justify-between border-b px-3.5 py-1.5 font-mono text-[11px]"
        style={{
          borderColor: 'var(--jin-border)',
          backgroundColor: 'var(--jin-bg)',
          color: 'var(--jin-muted)',
        }}
      >
        <span className="font-semibold uppercase tracking-wider">{language || 'text'}</span>
        <button
          type="button"
          onClick={handleCopy}
          className="flex items-center gap-1.5 rounded px-2 py-0.5 transition-colors hover:opacity-80"
          style={{ color: copied ? 'var(--jin-ok)' : 'var(--jin-fg)' }}
          title="Copy code to clipboard"
        >
          {copied ? <Check className="h-3 w-3" /> : <Copy className="h-3 w-3" />}
          <span>{copied ? 'Copied' : 'Copy'}</span>
        </button>
      </div>
      <pre className="overflow-x-auto p-3.5 font-mono leading-relaxed whitespace-pre jin-scroll">
        <code>{code}</code>
      </pre>
    </div>
  );
}

export function MarkdownContent({ content, className = '' }: MarkdownContentProps) {
  // Parse blocks: code blocks vs text blocks
  const parts: React.ReactNode[] = [];
  const codeBlockRegex = /```([a-zA-Z0-9_-]*)\n([\s\S]*?)```/g;

  let lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = codeBlockRegex.exec(content)) !== null) {
    if (match.index > lastIndex) {
      const textBefore = content.substring(lastIndex, match.index);
      parts.push(
        <div key={`text-${lastIndex}`} className="space-y-2">
          {renderTextParagraphs(textBefore)}
        </div>
      );
    }

    const language = match[1] || 'bash';
    const code = match[2];
    parts.push(
      <CodeBlock key={`code-${match.index}`} language={language} code={code.trimEnd()} />
    );

    lastIndex = match.index + match[0].length;
  }

  if (lastIndex < content.length) {
    const remainingText = content.substring(lastIndex);
    parts.push(
      <div key={`text-${lastIndex}`} className="space-y-2">
        {renderTextParagraphs(remainingText)}
      </div>
    );
  }

  return <div className={`leading-relaxed ${className}`}>{parts}</div>;
}

function renderTextParagraphs(raw: string): React.ReactNode[] {
  const lines = raw.split('\n');
  const elements: React.ReactNode[] = [];
  let currentList: string[] = [];
  let isNumberedList = false;

  const flushList = (key: string) => {
    if (currentList.length === 0) return;
    if (isNumberedList) {
      elements.push(
        <ol key={key} className="my-2 list-decimal space-y-1 pl-5 text-[13px]">
          {currentList.map((item, idx) => (
            <li key={idx}>{renderInlineMarkdown(item)}</li>
          ))}
        </ol>
      );
    } else {
      elements.push(
        <ul key={key} className="my-2 list-disc space-y-1 pl-5 text-[13px]">
          {currentList.map((item, idx) => (
            <li key={idx}>{renderInlineMarkdown(item)}</li>
          ))}
        </ul>
      );
    }
    currentList = [];
    isNumberedList = false;
  };

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const trimmed = line.trim();

    if (!trimmed) {
      flushList(`list-${i}`);
      continue;
    }

    // Headers
    if (trimmed.startsWith('### ')) {
      flushList(`list-${i}`);
      elements.push(
        <h4
          key={`h4-${i}`}
          className="mt-3 text-[14px] font-semibold"
          style={{ color: 'var(--jin-fg)' }}
        >
          {renderInlineMarkdown(trimmed.slice(4))}
        </h4>
      );
      continue;
    }

    if (trimmed.startsWith('## ')) {
      flushList(`list-${i}`);
      elements.push(
        <h3
          key={`h3-${i}`}
          className="mt-4 text-[15px] font-semibold"
          style={{ color: 'var(--jin-fg)' }}
        >
          {renderInlineMarkdown(trimmed.slice(3))}
        </h3>
      );
      continue;
    }

    if (trimmed.startsWith('# ')) {
      flushList(`list-${i}`);
      elements.push(
        <h2
          key={`h2-${i}`}
          className="mt-4 text-[16px] font-bold"
          style={{ color: 'var(--jin-fg)' }}
        >
          {renderInlineMarkdown(trimmed.slice(2))}
        </h2>
      );
      continue;
    }

    // Bullet lists
    if (trimmed.startsWith('- ') || trimmed.startsWith('* ')) {
      if (isNumberedList) flushList(`list-sw-${i}`);
      isNumberedList = false;
      currentList.push(trimmed.slice(2));
      continue;
    }

    // Numbered lists (e.g. "1. ")
    const numMatch = trimmed.match(/^(\d+)\.\s+(.*)$/);
    if (numMatch) {
      if (!isNumberedList && currentList.length > 0) flushList(`list-sw-${i}`);
      isNumberedList = true;
      currentList.push(numMatch[2]);
      continue;
    }

    // Regular line
    flushList(`list-${i}`);
    elements.push(
      <p key={`p-${i}`} className="text-[13px] leading-relaxed">
        {renderInlineMarkdown(trimmed)}
      </p>
    );
  }

  flushList('list-final');
  return elements;
}

function renderInlineMarkdown(text: string): React.ReactNode {
  // Parse inline code `code`, bold **text**, and links [text](url)
  const segments: React.ReactNode[] = [];
  const inlineRegex = /(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]+\]\([^)]+\))/g;

  let lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = inlineRegex.exec(text)) !== null) {
    if (match.index > lastIndex) {
      segments.push(text.substring(lastIndex, match.index));
    }

    const token = match[0];
    if (token.startsWith('`') && token.endsWith('`')) {
      segments.push(
        <code
          key={`code-${match.index}`}
          className="rounded px-1.5 py-0.5 font-mono text-[12px]"
          style={{
            backgroundColor: 'var(--jin-surface)',
            color: 'var(--jin-accent)',
            border: '1px solid var(--jin-border)',
          }}
        >
          {token.slice(1, -1)}
        </code>
      );
    } else if (token.startsWith('**') && token.endsWith('**')) {
      segments.push(
        <strong key={`strong-${match.index}`} className="font-semibold">
          {token.slice(2, -2)}
        </strong>
      );
    } else if (token.startsWith('[') && token.includes('](') && token.endsWith(')')) {
      const splitIdx = token.indexOf('](');
      const linkText = token.slice(1, splitIdx);
      const linkUrl = token.slice(splitIdx + 2, -1);
      segments.push(
        <a
          key={`a-${match.index}`}
          href={linkUrl}
          target="_blank"
          rel="noreferrer"
          className="underline hover:opacity-80"
          style={{ color: 'var(--jin-accent)' }}
        >
          {linkText}
        </a>
      );
    }

    lastIndex = match.index + token.length;
  }

  if (lastIndex < text.length) {
    segments.push(text.substring(lastIndex));
  }

  return <>{segments}</>;
}
