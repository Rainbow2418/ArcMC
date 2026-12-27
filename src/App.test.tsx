import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import App from './App';

describe('App baseline', () => {
  it('renders launcher title', () => {
    render(<App />);
    expect(screen.getByText(/MC Launcher/i)).toBeInTheDocument();
  });
});
