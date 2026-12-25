import { useState } from "react";
import { CalendarClock, Check, Paperclip, Pencil, Play, Trash2, X } from "lucide-react";
import { usePick } from "../store";
import { ScheduledMessage, toField, whenText } from "../schedule";

/** Date and time, with shortcuts. Calls back only with a time still to come. */
export function ScheduleForm({ onPick }: { onPick: (at: number) => void }) {
  const [value, setValue] = useState(() => toField(Math.ceil((Date.now() + 3_600_000) / 300_000) * 300_000));
  const at = new Date(value).getTime();
  const past = !(at > Date.now());
  const tomorrow = () => new Date(new Date().setHours(24 + 9, 0, 0, 0)).getTime();
  return (
    <form
      className="schedule-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (at > Date.now()) onPick(at);
      }}
    >
      <input
        type="datetime-local"
        aria-label="Date and time to send"
        value={value}
        min={toField(Date.now())}
        required
        autoFocus
        onChange={(e) => setValue(e.target.value)}
      />
      <div className="schedule-quick">
        <button type="button" className="chip-btn" onClick={() => setValue(toField(Date.now() + 3_600_000))}>
          In 1 hour
        </button>
        <button type="button" className="chip-btn" onClick={() => setValue(toField(Date.now() + 5 * 3_600_000))}>
          In 5 hours
        </button>
        <button type="button" className="chip-btn" onClick={() => setValue(toField(tomorrow()))}>
          Tomorrow 9:00
        </button>
      </div>
      <button type="submit" className="btn-primary" disabled={past}>
        {past ? "Pick a later time" : `Schedule for ${whenText(at)}`}
      </button>
    </form>
  );
}

function Row({ item, here }: { item: ScheduledMessage; here: boolean }) {
  const { updateScheduled, removeScheduled, sendScheduled } = usePick(
    "updateScheduled",
    "removeScheduled",
    "sendScheduled",
  );
  const [edit, setEdit] = useState<{ prompt: string; at: string } | null>(null);
  const at = edit ? new Date(edit.at).getTime() : 0;
  const valid = Boolean(edit && at > Date.now() && (edit.prompt.trim() || item.attachments.length > 0));
  const save = () => {
    if (!valid) return;
    updateScheduled(item.id, { prompt: edit!.prompt.trim(), at, missed: false });
    setEdit(null);
  };

  return (
    <div className="queue-item">
      <span className={item.missed ? "queue-idx missed" : "queue-idx"}>
        {item.missed ? "Missed " : ""}
        {whenText(item.at)}
      </span>
      {edit ? (
        <div className="queue-edit-wrap">
          <div className="schedule-edit">
            <textarea
              className="queue-edit-input"
              aria-label="Scheduled message"
              rows={2}
              value={edit.prompt}
              autoFocus
              onChange={(e) => setEdit({ ...edit, prompt: e.target.value })}
              onKeyDown={(e) => e.key === "Escape" && setEdit(null)}
            />
            <input
              type="datetime-local"
              aria-label="Date and time to send"
              value={edit.at}
              min={toField(Date.now())}
              onChange={(e) => setEdit({ ...edit, at: e.target.value })}
            />
          </div>
          <button type="button" className="queue-icon-btn save" disabled={!valid} onClick={save} aria-label="Save">
            <Check size={13} aria-hidden="true" />
          </button>
          <button type="button" className="queue-icon-btn" onClick={() => setEdit(null)} aria-label="Cancel editing">
            <X size={13} aria-hidden="true" />
          </button>
        </div>
      ) : (
        <>
          <div className="queue-item-body">
            <span className="queue-item-text" title={item.prompt}>
              {here ? "" : <strong>{item.chat}: </strong>}
              {item.prompt}
            </span>
            {item.attachments.length > 0 && (
              <span className="queue-item-att">
                <Paperclip size={10} aria-hidden="true" />
                {item.attachments.length}
              </span>
            )}
          </div>
          <div className="queue-item-actions">
            <button
              type="button"
              className="queue-icon-btn"
              title="Send now"
              aria-label="Send now"
              onClick={() => void sendScheduled(item.id)}
            >
              <Play size={12} aria-hidden="true" />
            </button>
            <button
              type="button"
              className="queue-icon-btn"
              title="Change message or time"
              aria-label="Change message or time"
              onClick={() => setEdit({ prompt: item.prompt, at: toField(Math.max(item.at, Date.now() + 3_600_000)) })}
            >
              <Pencil size={12} aria-hidden="true" />
            </button>
            <button
              type="button"
              className="queue-icon-btn danger"
              title="Delete"
              aria-label="Delete scheduled message"
              onClick={() => removeScheduled(item.id)}
            >
              <Trash2 size={12} aria-hidden="true" />
            </button>
          </div>
        </>
      )}
    </div>
  );
}

/** Every scheduled message, whichever chat it belongs to, so none is out of sight. */
export default function ScheduledMessages({ conversationId }: { conversationId: string | null }) {
  const { scheduled } = usePick("scheduled");
  if (scheduled.length === 0) return null;
  return (
    <div className="queue-panel" role="region" aria-label="Scheduled messages">
      <div className="queue-head">
        <div className="queue-head-left">
          <CalendarClock size={12} aria-hidden="true" />
          <span>Scheduled ({scheduled.length})</span>
        </div>
        <span>Sends while CiraCLI is open</span>
      </div>
      <div className="queue-list">
        {[...scheduled]
          .sort((a, b) => a.at - b.at)
          .map((m) => (
            <Row key={m.id} item={m} here={m.conversationId === conversationId} />
          ))}
      </div>
    </div>
  );
}
