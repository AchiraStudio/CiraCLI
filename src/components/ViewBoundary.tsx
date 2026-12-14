import { Component, ReactNode } from "react";

/** Keeps a crash in one view from blanking the whole window. */
export default class ViewBoundary extends Component<{ children: ReactNode }, { error: string }> {
  state = { error: "" };

  static getDerivedStateFromError(error: unknown) {
    return { error: String(error) };
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="hub-page">
        <section className="surface-card empty-state">
          <p>This view hit a problem and was stopped.</p>
          <p className="muted-note">{this.state.error}</p>
          <button type="button" className="btn-ghost" onClick={() => this.setState({ error: "" })}>
            Reload view
          </button>
        </section>
      </div>
    );
  }
}
