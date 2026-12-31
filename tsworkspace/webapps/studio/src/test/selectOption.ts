import { fireEvent, screen } from '@testing-library/react';

export async function selectOption(label: string, name: string | RegExp) {
  fireEvent.click(screen.getByRole('combobox', { name: label }));
  const option = await screen.findByRole('option', { name });
  fireEvent.pointerDown(option);
  fireEvent.click(option);
}
