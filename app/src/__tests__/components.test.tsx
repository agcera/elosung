/// <reference types="jest" />
import { fireEvent, render, screen } from '@testing-library/react-native';
import type { ReactNode } from 'react';

import { I18nProvider } from '../i18n';
import { ListBody, Pager, ReasonDialog, Segmented } from '../ui/data';
import { Field } from '../ui/kit';
import { PasswordFields } from '../ui/PasswordFields';

const wrap = async (ui: ReactNode) => render(<I18nProvider>{ui}</I18nProvider>);

describe('Pager', () => {
  it('moves between pages and disables the ends', async () => {
    const onPage = jest.fn();
    await wrap(<Pager page={1} perPage={25} total={60} onPage={onPage} />);
    expect(await screen.findByText('Page 1 of 3')).toBeTruthy();
    await fireEvent.press(screen.getByRole('button', { name: 'Previous' }));
    expect(onPage).not.toHaveBeenCalled();
    await fireEvent.press(screen.getByRole('button', { name: 'Next' }));
    expect(onPage).toHaveBeenCalledWith(2);
  });

  it('is hidden when everything fits on one page', async () => {
    await wrap(<Pager page={1} perPage={25} total={25} onPage={jest.fn()} />);
    expect(screen.queryByText(/Page 1/)).toBeNull();
  });
});

describe('ListBody', () => {
  const query = { isPending: false, isError: false, error: null, refetch: jest.fn() };
  const empty = { icon: 'sales' as const, title: 'No sales yet' };

  it('tells an empty list from a search without matches', async () => {
    await wrap(<ListBody query={query} items={[]} render={() => null} empty={empty} />);
    expect(await screen.findByText('No sales yet')).toBeTruthy();
    await wrap(<ListBody query={query} items={[]} render={() => null} empty={empty} filtered />);
    expect(await screen.findByText('No results')).toBeTruthy();
  });
});

describe('Segmented', () => {
  it('reports the chosen option', async () => {
    const onChange = jest.fn();
    await wrap(
      <Segmented
        label="Action"
        value="a"
        options={[
          { value: 'a', label: 'All' },
          { value: 'b', label: 'Changed' },
        ]}
        onChange={onChange}
      />,
    );
    await fireEvent.press(screen.getByText('Changed'));
    expect(onChange).toHaveBeenCalledWith('b');
  });
});

describe('ReasonDialog', () => {
  it('needs a reason before it confirms, and trims it', async () => {
    const onConfirm = jest.fn();
    await wrap(<ReasonDialog visible title="Void" confirmLabel="Void it" onConfirm={onConfirm} onClose={jest.fn()} />);
    await fireEvent.press(screen.getByRole('button', { name: 'Void it' }));
    expect(onConfirm).not.toHaveBeenCalled();
    await fireEvent.changeText(screen.getByLabelText('Reason'), '  Typo  ');
    await fireEvent.press(screen.getByRole('button', { name: 'Void it' }));
    expect(onConfirm).toHaveBeenCalledWith('Typo');
  });
});

describe('password fields', () => {
  it('masks the value until the eye button is pressed', async () => {
    await wrap(<Field label="Password" value="secret-value" password />);
    expect(screen.getByLabelText('Password').props.secureTextEntry).toBe(true);
    await fireEvent.press(screen.getByRole('button', { name: 'Show password' }));
    expect(screen.getByLabelText('Password').props.secureTextEntry).toBe(false);
    await fireEvent.press(screen.getByRole('button', { name: 'Hide password' }));
    expect(screen.getByLabelText('Password').props.secureTextEntry).toBe(true);
  });

  it('reveals the new password and its confirmation together', async () => {
    await wrap(<PasswordFields value="a" onChange={jest.fn()} confirm="a" onConfirm={jest.fn()} />);
    await fireEvent.press(screen.getAllByRole('button', { name: 'Show password' })[0]);
    expect(screen.getByLabelText('New password').props.secureTextEntry).toBe(false);
    expect(screen.getByLabelText('Confirm password').props.secureTextEntry).toBe(false);
  });
});
