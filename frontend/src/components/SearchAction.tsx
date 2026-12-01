import React, { useState } from 'react';

interface SearchActionProps extends Omit<React.ButtonHTMLAttributes<HTMLButtonElement>, 'children' | 'title' | 'type' | 'onMouseDown'> {
  active: boolean;
  label: string;
}

export function SearchAction({ active, label, ...props }: SearchActionProps) {
  const actionLabel = active ? 'Clear search' : label;
  return (
    <button
      {...props}
      type="button"
      data-search-action
      title={actionLabel}
      aria-label={actionLabel}
      onMouseDown={event => {
        // Keep an empty inline field from closing on blur before the click clears it.
        if (active) event.preventDefault();
      }}
    >
      <span className="material-symbols-outlined" aria-hidden="true">{active ? 'close' : 'search'}</span>
    </button>
  );
}

interface SearchFieldProps {
  inputRef: React.RefObject<HTMLInputElement | null>;
  value: string;
  onChange: (value: string) => void;
  label: string;
  placeholder?: string;
  inputClassName?: string;
  buttonClassName?: string;
  onKeyDown?: React.KeyboardEventHandler<HTMLInputElement>;
  controls?: string;
  activeDescendant?: string;
}

export function SearchField({ inputRef, value, onChange, label, placeholder, inputClassName, buttonClassName, onKeyDown, controls, activeDescendant }: SearchFieldProps) {
  const [focused, setFocused] = useState(false);
  const active = focused || value.length > 0;
  return (
    <>
      <SearchAction
        active={active}
        label={label}
        className={buttonClassName}
        onClick={() => {
          if (active) {
            onChange('');
            inputRef.current?.blur();
          } else {
            inputRef.current?.focus();
          }
        }}
      />
      <input
        ref={inputRef}
        type="text"
        role={controls ? 'combobox' : 'searchbox'}
        aria-expanded={controls ? true : undefined}
        aria-autocomplete={controls ? 'list' : undefined}
        aria-controls={controls}
        aria-activedescendant={activeDescendant}
        className={inputClassName}
        aria-label={label}
        placeholder={placeholder ?? label}
        value={value}
        onChange={event => onChange(event.target.value)}
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        onKeyDown={onKeyDown}
      />
    </>
  );
}
