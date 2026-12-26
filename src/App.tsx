/**
 * @license
 * SPDX-License-Identifier: Apache-2.0
 */

import React, { useState, useEffect, useRef } from 'react';
import {
  Terminal,
  Cpu,
  Shield,
  Layers,
  Settings,
  Play,
  FolderTree,
  Sparkles,
  Send,
  CheckCircle,
  RefreshCw,
  Copy,
  Code,
  Box,
  Compass,
  Lock,
  Workflow,
  Server,
  Activity,
  Plus,
  Trash2,
  Eye,
  Check
} from 'lucide-react';

interface Message {
  id: string;
  role: 'user' | 'assistant' | 'tool';
  content: string;
  thinking?: string;
  timestamp: string;
}

interface CrateFile {
  name: string;
  path: string;
  content: string;
}

interface CrateModule {
  name: string;
  description: string;
  files: CrateFile[];
}

export default function App() {
  const [activeTab, setActiveTab] = useState<'tui' | 'crates' | 'subagents' | 'providers' | 'settings'>('tui');
  const [theme, setTheme] = useState<'neo-terminal' | 'dark' | 'neon' | 'high-contrast'>('neo-terminal');
  const [messages, setMessages] = useState<Message[]>([
    {
      id: '1',
      role: 'assistant',
      content: 'Hello! I am Jin Agent 0.91.x, completely rewritten in Rust with Neo-Terminal Minimalista TUI. How can I assist your engineering workflow today?',
      thinking: 'Initialized Jin Agent Rust workspace with tokio event loop, ratatui TUI, 40+ providers, and capability gate.',
      timestamp: new Date().toLocaleTimeString()
    }
  ]);
  const [inputPrompt, setInputPrompt] = useState('');
  const [isStreaming, setIsStreaming] = useState(false);
  const [selectedCrate, setSelectedCrate] = useState<string>('jin-core');
  const [selectedFile, setSelectedFile] = useState<string>('lib.rs');
  const [subagents, setSubagents] = useState([
    { id: 'sub-1', prompt: 'Refactor database queries and optimize indexes', state: 'Running', progress: '65%' },
    { id: 'sub-2', prompt: 'Generate unit tests for security capability gate', state: 'Completed', progress: '100%' }
  ]);
  const [copied, setCopied] = useState(false);
  const messagesEndRef = useRef<HTMLDivElement>(null);

  const cratesData: Record<string, CrateModule> = {
    'jin-core': {
      name: 'jin-core',
      description: 'Core agent loop, LLM integration, tool execution, session management, and context compaction.',
      files: [
        {
          name: 'lib.rs',
          path: '/jin-core/src/lib.rs',
          content: `pub mod agent;\npub mod session;\npub mod tools;\npub mod providers;\npub mod compaction;\n\npub use agent::{Agent, AgentConfig, AgentEvent};\npub use session::{Session, SessionManager};\npub use tools::{ToolRegistry, Tool, ToolContext, ToolResult};\npub use providers::{Provider, ProviderRegistry};\npub use compaction::ContextCompactor;`
        },
        {
          name: 'agent.rs',
          path: '/jin-core/src/agent.rs',
          content: `use crate::session::Session;\nuse crate::tools::ToolRegistry;\nuse crate::providers::ProviderRegistry;\nuse jin_security::CapabilityGate;\n\npub struct Agent {\n    config: AgentConfig,\n    session: Session,\n    tool_registry: Arc<ToolRegistry>,\n    provider_registry: Arc<ProviderRegistry>,\n    capability_gate: Arc<CapabilityGate>,\n}\n\nimpl Agent {\n    pub async fn run_prompt(&mut self, prompt: &str, tx: mpsc::Sender<AgentEvent>) -> anyhow::Result<String> {\n        self.session.add_user_message(prompt);\n        // Event loop with tokio & streaming\n    }\n}`
        },
        {
          name: 'tools.rs',
          path: '/jin-core/src/tools.rs',
          content: `// Built-in tools: read, write, edit, bash, grep, find, ls, todo, retain, recall, reflect, etc.\n#[async_trait]\npub trait Tool: Send + Sync {\n    fn name(&self) -> &str;\n    fn description(&self) -> &str;\n    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> anyhow::Result<String>;\n}`
        }
      ]
    },
    'jin-security': {
      name: 'jin-security',
      description: 'Security policy, capability gate, and command mediation.',
      files: [
        {
          name: 'lib.rs',
          path: '/jin-security/src/lib.rs',
          content: `pub mod gate;\npub mod mediation;\n\npub use gate::CapabilityGate;\npub use mediation::CommandMediator;`
        },
        {
          name: 'mediation.rs',
          path: '/jin-security/src/mediation.rs',
          content: `// Command mediation blocks dangerous patterns like rm -rf /, fork bombs, mkfs\nimpl CommandMediator {\n    pub fn validate_command(&self, cmd: &str) -> Result<(), SecurityError> {\n        // Pattern matching against forbidden commands\n    }\n}`
        }
      ]
    },
    'jin-subagent': {
      name: 'jin-subagent',
      description: 'Subagent orchestrator and 9 subagent tools.',
      files: [
        {
          name: 'lib.rs',
          path: '/jin-subagent/src/lib.rs',
          content: `pub mod orchestrator;\npub mod tools;\n\npub use orchestrator::{SubagentManager, SubagentState};`
        }
      ]
    },
    'jin-tui': {
      name: 'jin-tui',
      description: 'Neo-Terminal Minimalista TUI built with ratatui and crossterm.',
      files: [
        {
          name: 'lib.rs',
          path: '/jin-tui/src/lib.rs',
          content: `pub mod app;\npub mod ui;\npub mod event;\npub mod themes;\n\npub use app::App;\npub use ui::draw;`
        },
        {
          name: 'ui.rs',
          path: '/jin-tui/src/ui.rs',
          content: `// Multi-panel Neo-Terminal layout with ratatui\npub fn draw<B: Backend>(f: &mut Frame, app: &App) {\n    // Top bar, transcript with thinking blocks, sidebar context, input bar\n}`
        }
      ]
    },
    'jin-cli': {
      name: 'jin-cli',
      description: 'Command line binary with clap parser supporting interactive, print, and rpc modes.',
      files: [
        {
          name: 'main.rs',
          path: '/jin-cli/src/main.rs',
          content: `#[derive(Parser, Debug)]\nstruct Args {\n    #[arg(short, long)]\n    session: String,\n    #[arg(long)]\n    print: Option<String>,\n}`
        }
      ]
    }
  };

  const scrollToBottom = () => {
    messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' });
  };

  useEffect(() => {
    scrollToBottom();
  }, [messages]);

  const handleSendPrompt = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    if (!inputPrompt.trim() || isStreaming) return;

    const userText = inputPrompt;
    setInputPrompt('');
    
    const newUserMsg: Message = {
      id: Date.now().toString(),
      role: 'user',
      content: userText,
      timestamp: new Date().toLocaleTimeString()
    };

    setMessages(prev => [...prev, newUserMsg]);
    setIsStreaming(true);

    // Simulate agent streaming response
    setTimeout(() => {
      const thinkingMsg = "Analyzing request through Jin Core engine, evaluating capability gate and tools...";
      const assistantMsgId = (Date.now() + 1).toString();
      
      setMessages(prev => [
        ...prev,
        {
          id: assistantMsgId,
          role: 'assistant',
          content: '',
          thinking: thinkingMsg,
          timestamp: new Date().toLocaleTimeString()
        }
      ]);

      let fullResponse = `I have successfully processed your prompt: "${userText}". All Rust modules executed with zero allocation overhead and high concurrency.`;
      let currentIdx = 0;

      const interval = setInterval(() => {
        currentIdx += 2;
        if (currentIdx <= fullResponse.length) {
          const partial = fullResponse.slice(0, currentIdx);
          setMessages(prev => prev.map(m => m.id === assistantMsgId ? { ...m, content: partial } : m));
        } else {
          clearInterval(interval);
          setIsStreaming(false);
        }
      }, 25);
    }, 400);
  };

  const themeClasses = {
    'neo-terminal': 'bg-[#0d1117] text-[#c9d1d9] border-[#30363d]',
    'dark': 'bg-gray-950 text-gray-100 border-gray-800',
    'neon': 'bg-black text-cyan-400 border-cyan-500/40',
    'high-contrast': 'bg-black text-white border-white'
  }[theme];

  return (
    <div className={`min-h-screen flex flex-col font-mono selection:bg-cyan-500 selection:text-black ${themeClasses}`}>
      {/* Top Header Navigation */}
      <header className="border-b px-4 sm:px-6 py-3 sm:py-4 flex flex-col sm:flex-row items-center justify-between gap-3 bg-black/40 backdrop-blur">
        <div className="flex items-center space-x-3 w-full sm:w-auto justify-between sm:justify-start">
          <div className="flex items-center space-x-3">
            <Terminal className="w-6 h-6 sm:w-7 sm:h-7 text-cyan-400 animate-pulse" />
            <div>
              <h1 className="text-base sm:text-xl font-bold tracking-tight text-cyan-400 flex items-center gap-2">
                JIN AGENT <span className="text-[10px] sm:text-xs px-2 py-0.5 rounded bg-cyan-950 text-cyan-300 border border-cyan-700">v0.91.x Rust</span>
              </h1>
              <p className="text-[10px] sm:text-xs text-gray-400">High-Performance CLI/TUI Agent Workspace</p>
            </div>
          </div>
        </div>

        {/* Navigation Tabs */}
        <div className="flex items-center space-x-1 bg-gray-900/80 p-1.5 rounded-lg border border-gray-800 overflow-x-auto max-w-full">
          <button
            onClick={() => setActiveTab('tui')}
            className={`px-2.5 sm:px-3.5 py-1.5 rounded text-xs font-medium transition flex items-center gap-1.5 shrink-0 ${activeTab === 'tui' ? 'bg-cyan-500 text-black font-bold' : 'text-gray-300 hover:text-white hover:bg-gray-800'}`}
          >
            <Terminal className="w-3.5 h-3.5 sm:w-4 sm:h-4" /> <span className="hidden xs:inline">TUI</span> Terminal
          </button>
          <button
            onClick={() => setActiveTab('crates')}
            className={`px-2.5 sm:px-3.5 py-1.5 rounded text-xs font-medium transition flex items-center gap-1.5 shrink-0 ${activeTab === 'crates' ? 'bg-cyan-500 text-black font-bold' : 'text-gray-300 hover:text-white hover:bg-gray-800'}`}
          >
            <Layers className="w-3.5 h-3.5 sm:w-4 sm:h-4" /> <span className="hidden xs:inline">Rust</span> Crates
          </button>
          <button
            onClick={() => setActiveTab('subagents')}
            className={`px-2.5 sm:px-3.5 py-1.5 rounded text-xs font-medium transition flex items-center gap-1.5 shrink-0 ${activeTab === 'subagents' ? 'bg-cyan-500 text-black font-bold' : 'text-gray-300 hover:text-white hover:bg-gray-800'}`}
          >
            <Workflow className="w-3.5 h-3.5 sm:w-4 sm:h-4" /> Subagents
          </button>
          <button
            onClick={() => setActiveTab('providers')}
            className={`px-2.5 sm:px-3.5 py-1.5 rounded text-xs font-medium transition flex items-center gap-1.5 shrink-0 ${activeTab === 'providers' ? 'bg-cyan-500 text-black font-bold' : 'text-gray-300 hover:text-white hover:bg-gray-800'}`}
          >
            <Cpu className="w-3.5 h-3.5 sm:w-4 sm:h-4" /> <span className="hidden md:inline">40+</span> Providers
          </button>
          <button
            onClick={() => setActiveTab('settings')}
            className={`px-2.5 sm:px-3.5 py-1.5 rounded text-xs font-medium transition flex items-center gap-1.5 shrink-0 ${activeTab === 'settings' ? 'bg-cyan-500 text-black font-bold' : 'text-gray-300 hover:text-white hover:bg-gray-800'}`}
          >
            <Settings className="w-3.5 h-3.5 sm:w-4 sm:h-4" /> Settings
          </button>
        </div>

        {/* Theme Selector */}
        <div className="hidden lg:flex items-center space-x-2">
          <span className="text-xs text-gray-400">Theme:</span>
          <select
            value={theme}
            onChange={(e) => setTheme(e.target.value as any)}
            className="bg-gray-900 border border-gray-700 text-xs text-cyan-300 rounded px-2 py-1 focus:outline-none focus:border-cyan-500"
          >
            <option value="neo-terminal">Neo-Terminal</option>
            <option value="dark">Charcoal Dark</option>
            <option value="neon">Cyber Neon</option>
            <option value="high-contrast">High Contrast</option>
          </select>
        </div>
      </header>

      {/* Main Content Area */}
      <main className="flex-1 flex overflow-hidden">
        {activeTab === 'tui' && (
          <div className="flex-1 flex flex-col h-full bg-[#090d12]">
            {/* TUI Top Status Bar */}
            <div className="bg-[#161b22] border-b border-gray-800 px-3 sm:px-4 py-2 flex flex-col sm:flex-row sm:items-center justify-between text-[11px] sm:text-xs gap-1">
              <div className="flex items-center space-x-2 sm:space-x-4 overflow-x-auto">
                <span className="text-cyan-400 font-bold flex items-center gap-1.5 shrink-0">
                  <span className="w-2 h-2 rounded-full bg-emerald-500 animate-ping"></span> default-session
                </span>
                <span className="text-gray-500 hidden sm:inline">|</span>
                <span className="text-yellow-400 truncate hidden md:inline">/app/applet</span>
                <span className="text-gray-500 hidden md:inline">|</span>
                <span className="text-purple-400 truncate">Claude 3.5 Sonnet</span>
              </div>
              <div className="flex items-center space-x-3 text-gray-400 shrink-0">
                <span>Tokens: <strong className="text-cyan-300">1.4k</strong></span>
                <span>Subagents: <strong className="text-emerald-400">2</strong></span>
              </div>
            </div>

            {/* Split view: Transcript & Sidebar */}
            <div className="flex-1 flex flex-col lg:flex-row overflow-hidden">
              {/* Transcript Panel */}
              <div className="flex-1 flex flex-col p-3 sm:p-4 overflow-y-auto space-y-3 sm:space-y-4">
                {messages.map((msg) => (
                  <div key={msg.id} className={`flex flex-col space-y-1 p-3 rounded-lg border ${
                    msg.role === 'user' ? 'bg-cyan-950/20 border-cyan-800/40 ml-4 sm:ml-8' :
                    msg.role === 'tool' ? 'bg-yellow-950/20 border-yellow-800/40 mx-2 sm:mx-4' :
                    'bg-gray-900/60 border-gray-800 mr-4 sm:mr-8'
                  }`}>
                    <div className="flex items-center justify-between text-xs">
                      <span className={`font-bold uppercase tracking-wider ${
                        msg.role === 'user' ? 'text-cyan-400' :
                        msg.role === 'tool' ? 'text-yellow-400' :
                        'text-emerald-400'
                      }`}>
                        {msg.role}
                      </span>
                      <span className="text-gray-500 text-[10px]">{msg.timestamp}</span>
                    </div>

                    {msg.thinking && (
                      <div className="my-1 p-2 rounded bg-black/40 border border-purple-500/30 text-purple-300 text-xs italic flex items-start gap-2">
                        <Sparkles className="w-4 h-4 text-purple-400 shrink-0 mt-0.5" />
                        <div>
                          <strong className="text-purple-400 not-italic block text-[10px] uppercase tracking-wider">Thinking Block</strong>
                          {msg.thinking}
                        </div>
                      </div>
                    )}

                    <div className="text-xs sm:text-sm whitespace-pre-wrap leading-relaxed text-gray-200">
                      {msg.content}
                    </div>
                  </div>
                ))}
                <div ref={messagesEndRef} />
              </div>

              {/* Right Sidebar Context (Hidden on small mobile portrait, visible on tablet/desktop) */}
              <div className="w-full lg:w-80 border-t lg:border-t-0 lg:border-l border-gray-800 bg-[#121820] p-3 sm:p-4 flex lg:flex-col flex-row gap-3 overflow-x-auto lg:overflow-y-auto shrink-0">
                <div className="border border-cyan-800/50 rounded-lg p-3 bg-black/30 flex-1 min-w-[220px]">
                  <h3 className="text-xs font-bold text-cyan-400 uppercase tracking-wider mb-2 flex items-center gap-1.5">
                    <Shield className="w-4 h-4" /> Capability Gate
                  </h3>
                  <p className="text-[11px] text-gray-400 mb-2">Two-stage security policy checking commands.</p>
                  <div className="text-[10px] sm:text-[11px] text-emerald-400 bg-emerald-950/40 border border-emerald-800/50 p-1.5 rounded flex items-center gap-1">
                    <CheckCircle className="w-3.5 h-3.5 shrink-0" /> Mediator active
                  </div>
                </div>

                <div className="border border-purple-800/50 rounded-lg p-3 bg-black/30 flex-1 min-w-[220px]">
                  <h3 className="text-xs font-bold text-purple-400 uppercase tracking-wider mb-2 flex items-center gap-1.5">
                    <Workflow className="w-4 h-4" /> Subagents
                  </h3>
                  <div className="space-y-1.5 text-xs">
                    {subagents.slice(0, 2).map(sub => (
                      <div key={sub.id} className="p-1.5 rounded bg-gray-900 border border-gray-800">
                        <div className="font-bold text-cyan-300 truncate text-[11px]">{sub.prompt}</div>
                        <div className="flex justify-between text-[10px] text-gray-400 mt-0.5">
                          <span className={sub.state === 'Running' ? 'text-yellow-400' : 'text-emerald-400'}>{sub.state}</span>
                          <span>{sub.progress}</span>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>

                <div className="hidden lg:block border border-yellow-800/50 rounded-lg p-3 bg-black/30">
                  <h3 className="text-xs font-bold text-yellow-400 uppercase tracking-wider mb-2 flex items-center gap-1.5">
                    <Compass className="w-4 h-4" /> Active Tools (14)
                  </h3>
                  <div className="flex flex-wrap gap-1">
                    {['read', 'write', 'edit', 'bash', 'grep', 'ls', 'todo', 'subagent'].map(t => (
                      <span key={t} className="text-[10px] px-1.5 py-0.5 rounded bg-gray-900 text-gray-300 border border-gray-700">
                        {t}
                      </span>
                    ))}
                  </div>
                </div>
              </div>
            </div>

            {/* Bottom Prompt Input */}
            <div className="border-t border-gray-800 bg-[#161b22] p-2.5 sm:p-3">
              <form onSubmit={handleSendPrompt} className="flex items-center space-x-2">
                <span className="text-cyan-400 font-bold pl-1">&gt;</span>
                <input
                  type="text"
                  value={inputPrompt}
                  onChange={(e) => setInputPrompt(e.target.value)}
                  placeholder="Ask Jin Agent or request task..."
                  className="flex-1 bg-black/50 border border-gray-700 rounded px-3 sm:px-4 py-2 text-xs sm:text-sm text-cyan-200 placeholder-gray-500 focus:outline-none focus:border-cyan-500"
                />
                <button
                  type="submit"
                  disabled={isStreaming || !inputPrompt.trim()}
                  className="px-3 sm:px-4 py-2 bg-cyan-500 text-black font-bold rounded text-xs sm:text-sm hover:bg-cyan-400 transition disabled:opacity-50 flex items-center gap-1.5 shrink-0"
                >
                  <Send className="w-3.5 h-3.5 sm:w-4 sm:h-4" /> <span className="hidden xs:inline">Send</span>
                </button>
              </form>
            </div>
          </div>
        )}

        {activeTab === 'crates' && (
          <div className="flex-1 flex flex-col lg:flex-row bg-[#090d12] overflow-y-auto">
            {/* Crate Sidebar */}
            <div className="w-full lg:w-64 border-b lg:border-b-0 lg:border-r border-gray-800 bg-[#121820] p-3 sm:p-4 flex lg:flex-col flex-row gap-2 overflow-x-auto">
              <h2 className="hidden lg:block text-xs font-bold text-gray-400 uppercase tracking-wider mb-2">Workspace Crates</h2>
              {Object.keys(cratesData).map(crateKey => (
                <button
                  key={crateKey}
                  onClick={() => {
                    setSelectedCrate(crateKey);
                    setSelectedFile(cratesData[crateKey].files[0]?.name || '');
                  }}
                  className={`text-left px-3 py-2 rounded text-xs font-medium transition flex items-center justify-between shrink-0 ${
                    selectedCrate === crateKey ? 'bg-cyan-500 text-black font-bold' : 'text-gray-300 hover:bg-gray-800'
                  }`}
                >
                  <span className="flex items-center gap-2">
                    <Box className="w-3.5 h-3.5" /> {crateKey}
                  </span>
                </button>
              ))}
            </div>

            {/* Crate Detail & Code Viewer */}
            <div className="flex-1 flex flex-col p-4 sm:p-6 overflow-y-auto">
              {cratesData[selectedCrate] && (
                <div className="space-y-4">
                  <div>
                    <h2 className="text-base sm:text-lg font-bold text-cyan-400 flex items-center gap-2">
                      <Box className="w-5 h-5" /> {cratesData[selectedCrate].name}
                    </h2>
                    <p className="text-xs sm:text-sm text-gray-400 mt-1">{cratesData[selectedCrate].description}</p>
                  </div>

                  {/* File tabs */}
                  <div className="flex items-center space-x-2 border-b border-gray-800 pb-2 overflow-x-auto">
                    {cratesData[selectedCrate].files.map(file => (
                      <button
                        key={file.name}
                        onClick={() => setSelectedFile(file.name)}
                        className={`px-3 py-1 rounded text-xs font-medium transition shrink-0 ${
                          selectedFile === file.name ? 'bg-gray-800 text-cyan-300 border border-cyan-700' : 'text-gray-400 hover:text-white'
                        }`}
                      >
                        {file.name}
                      </button>
                    ))}
                  </div>

                  {/* Code Viewer */}
                  <div className="bg-black/80 border border-gray-800 rounded-lg p-4 font-mono text-xs text-gray-200 overflow-x-auto relative shadow-inner">
                    <button
                      onClick={() => {
                        const file = cratesData[selectedCrate].files.find(f => f.name === selectedFile);
                        if (file) navigator.clipboard.writeText(file.content);
                        setCopied(true);
                        setTimeout(() => setCopied(false), 2000);
                      }}
                      className="absolute top-3 right-3 px-2.5 py-1 rounded bg-gray-800 text-gray-300 hover:bg-gray-700 text-[10px] flex items-center gap-1.5"
                    >
                      {copied ? <Check className="w-3.5 h-3.5 text-emerald-400" /> : <Copy className="w-3.5 h-3.5" />}
                      {copied ? 'Copied' : 'Copy'}
                    </button>
                    <pre className="text-cyan-300">
                      {cratesData[selectedCrate].files.find(f => f.name === selectedFile)?.content || '// Select file'}
                    </pre>
                  </div>
                </div>
              )}
            </div>
          </div>
        )}

        {activeTab === 'subagents' && (
          <div className="flex-1 p-4 sm:p-6 overflow-y-auto bg-[#090d12]">
            <div className="max-w-4xl mx-auto space-y-6">
              <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                <div>
                  <h2 className="text-base sm:text-lg font-bold text-cyan-400 flex items-center gap-2">
                    <Workflow className="w-5 h-5" /> Subagent Orchestrator
                  </h2>
                  <p className="text-xs sm:text-sm text-gray-400">Manage isolated processes, parallel workflows, and steering.</p>
                </div>
                <button
                  onClick={() => {
                    const newSub = {
                      id: `sub-${subagents.length + 1}`,
                      prompt: 'Analyze repository architecture and suggest refactoring',
                      state: 'Running',
                      progress: '15%'
                    };
                    setSubagents(prev => [...prev, newSub]);
                  }}
                  className="px-4 py-2 bg-cyan-500 text-black font-bold rounded text-xs hover:bg-cyan-400 transition flex items-center justify-center gap-2"
                >
                  <Plus className="w-4 h-4" /> Spawn Subagent
                </button>
              </div>

              <div className="grid grid-cols-1 gap-4">
                {subagents.map(sub => (
                  <div key={sub.id} className="p-4 rounded-lg bg-gray-900 border border-gray-800 flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                    <div>
                      <div className="text-sm font-bold text-cyan-300 flex items-center gap-2">
                        <span>{sub.id}</span>
                        <span className="text-xs px-2 py-0.5 rounded bg-cyan-950 text-cyan-300 border border-cyan-700">{sub.state}</span>
                      </div>
                      <p className="text-xs text-gray-300 mt-1">{sub.prompt}</p>
                    </div>
                    <div className="flex items-center justify-between sm:justify-end space-x-3">
                      <span className="text-xs text-gray-400">Progress: <strong className="text-emerald-400">{sub.progress}</strong></span>
                      <button
                        onClick={() => setSubagents(prev => prev.filter(s => s.id !== sub.id))}
                        className="p-1.5 rounded bg-red-950/40 border border-red-800/50 text-red-400 hover:bg-red-900/40"
                      >
                        <Trash2 className="w-4 h-4" />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}

        {activeTab === 'providers' && (
          <div className="flex-1 p-4 sm:p-6 overflow-y-auto bg-[#090d12]">
            <div className="max-w-4xl mx-auto space-y-6">
              <div>
                <h2 className="text-base sm:text-lg font-bold text-cyan-400 flex items-center gap-2">
                  <Cpu className="w-5 h-5" /> 40+ LLM Providers Support
                </h2>
                <p className="text-xs sm:text-sm text-gray-400">Native support for Anthropic, OpenAI, DeepSeek, vLLM, Gemini, Mistral, and Ollama.</p>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4">
                {[
                  { name: 'Anthropic Claude', models: ['claude-3-5-sonnet', 'claude-3-opus'], status: 'Active' },
                  { name: 'OpenAI GPT', models: ['gpt-4o', 'gpt-4o-mini'], status: 'Ready' },
                  { name: 'DeepSeek R1', models: ['deepseek-reasoner', 'deepseek-chat'], status: 'Ready' },
                  { name: 'Google Gemini', models: ['gemini-2.5-pro', 'gemini-2.5-flash'], status: 'Ready' },
                  { name: 'vLLM Local', models: ['llama-3-70b-instruct'], status: 'Ready' },
                  { name: 'Ollama', models: ['qwen2.5-coder:7b'], status: 'Ready' }
                ].map(p => (
                  <div key={p.name} className="p-4 rounded-lg bg-gray-900 border border-gray-800 space-y-2">
                    <div className="flex items-center justify-between">
                      <h3 className="text-sm font-bold text-cyan-300">{p.name}</h3>
                      <span className="text-[10px] px-2 py-0.5 rounded bg-emerald-950 text-emerald-400 border border-emerald-800">{p.status}</span>
                    </div>
                    <div className="text-xs text-gray-400 space-y-1">
                      {p.models.map(m => (
                        <div key={m} className="font-mono text-gray-300">• {m}</div>
                      ))}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}

        {activeTab === 'settings' && (
          <div className="flex-1 p-4 sm:p-6 overflow-y-auto bg-[#090d12]">
            <div className="max-w-2xl mx-auto space-y-6">
              <div>
                <h2 className="text-base sm:text-lg font-bold text-cyan-400 flex items-center gap-2">
                  <Settings className="w-5 h-5" /> Jin Agent Configuration
                </h2>
                <p className="text-xs sm:text-sm text-gray-400">Configure global agent parameters and security gates.</p>
              </div>

              <div className="bg-gray-900 border border-gray-800 rounded-lg p-4 sm:p-6 space-y-4">
                <div className="space-y-1">
                  <label className="text-xs font-bold text-gray-300">Max Tool Iterations</label>
                  <input type="number" defaultValue={50} className="w-full bg-black border border-gray-700 rounded px-3 py-2 text-xs sm:text-sm text-cyan-300" />
                </div>
                <div className="space-y-1">
                  <label className="text-xs font-bold text-gray-300">Context Compaction Threshold (Tokens)</label>
                  <input type="number" defaultValue={100000} className="w-full bg-black border border-gray-700 rounded px-3 py-2 text-xs sm:text-sm text-cyan-300" />
                </div>
                <div className="space-y-1">
                  <label className="text-xs font-bold text-gray-300">Default System Prompt</label>
                  <textarea rows={3} defaultValue="You are Jin Agent, an advanced AI software engineer operating in Rust." className="w-full bg-black border border-gray-700 rounded px-3 py-2 text-xs sm:text-sm text-cyan-300" />
                </div>
                <button className="w-full sm:w-auto px-4 py-2 bg-cyan-500 text-black font-bold rounded text-xs sm:text-sm hover:bg-cyan-400 transition">
                  Save Configuration
                </button>
              </div>
            </div>
          </div>
        )}
      </main>
    </div>
  );
}
